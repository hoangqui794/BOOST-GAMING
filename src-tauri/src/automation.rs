use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Manager};

use crate::detector::ProcessMonitor;
use crate::error::{AppError, AppResult};
use crate::games;
use crate::models::{AutomationSettings, AutomationStatus, PowerPlanMode};
use crate::optimizer;
use crate::perf::PerfRecorder;
use crate::ram;
use crate::rollback::RollbackStore;
use crate::services;

const KEY_AUTO_BOOST: &str = "auto_boost_enabled";
const KEY_AUTO_RAM: &str = "auto_ram_clean_enabled";
const KEY_RAM_THRESHOLD: &str = "ram_threshold_percent";
const KEY_RAM_COOLDOWN: &str = "ram_cooldown_secs";
const KEY_AUTO_HIDE: &str = "auto_hide_on_game";
const KEY_SMART_COOLDOWN: &str = "in_game_smart_cooldown";
const KEY_AUTO_PAUSE_SERVICES: &str = "auto_pause_services_on_game";

pub struct AutomationController {
    state: Mutex<AutomationStatus>,
}

impl AutomationController {
    pub fn new(store: &RollbackStore) -> Self {
        let mut settings = AutomationSettings::default();
        if let Ok(Some(v)) = store.get_setting(KEY_AUTO_BOOST) {
            settings.auto_boost_enabled = v == "true";
        }
        if let Ok(Some(v)) = store.get_setting(KEY_AUTO_RAM) {
            settings.auto_ram_clean_enabled = v == "true";
        }
        if let Ok(Some(v)) = store.get_setting(KEY_RAM_THRESHOLD) {
            if let Ok(parsed) = v.parse::<u8>() {
                settings.ram_threshold_percent = parsed.clamp(50, 95);
            }
        }
        if let Ok(Some(v)) = store.get_setting(KEY_RAM_COOLDOWN) {
            if let Ok(parsed) = v.parse::<u64>() {
                settings.ram_cooldown_secs = parsed.clamp(30, 600);
            }
        }
        if let Ok(Some(v)) = store.get_setting(KEY_AUTO_HIDE) {
            settings.auto_hide_on_game = v == "true";
        }
        if let Ok(Some(v)) = store.get_setting(KEY_SMART_COOLDOWN) {
            settings.in_game_smart_cooldown = v == "true";
        }
        if let Ok(Some(v)) = store.get_setting(KEY_AUTO_PAUSE_SERVICES) {
            settings.auto_pause_services_on_game = v == "true";
        }

        Self {
            state: Mutex::new(AutomationStatus {
                settings,
                ..AutomationStatus::default()
            }),
        }
    }

    pub fn status(&self) -> AutomationStatus {
        self.state.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn update_settings(
        &self,
        store: &RollbackStore,
        mut incoming: AutomationSettings,
    ) -> AppResult<AutomationStatus> {
        incoming.ram_threshold_percent = incoming.ram_threshold_percent.clamp(50, 95);
        incoming.ram_cooldown_secs = incoming.ram_cooldown_secs.clamp(30, 600);

        store.set_setting(KEY_AUTO_BOOST, &incoming.auto_boost_enabled.to_string())?;
        store.set_setting(KEY_AUTO_RAM, &incoming.auto_ram_clean_enabled.to_string())?;
        store.set_setting(
            KEY_RAM_THRESHOLD,
            &incoming.ram_threshold_percent.to_string(),
        )?;
        store.set_setting(KEY_RAM_COOLDOWN, &incoming.ram_cooldown_secs.to_string())?;
        store.set_setting(KEY_AUTO_HIDE, &incoming.auto_hide_on_game.to_string())?;
        store.set_setting(
            KEY_SMART_COOLDOWN,
            &incoming.in_game_smart_cooldown.to_string(),
        )?;
        store.set_setting(
            KEY_AUTO_PAUSE_SERVICES,
            &incoming.auto_pause_services_on_game.to_string(),
        )?;

        let mut guard = self.state.lock().map_err(|_| AppError::StateLock)?;
        guard.settings = incoming;
        Ok(guard.clone())
    }

    pub fn record_ram_clean(&self, freed_mb: i64, unix_ts: i64, is_auto: bool) {
        if let Ok(mut guard) = self.state.lock() {
            guard.last_ram_clean_unix = Some(unix_ts);
            guard.last_ram_freed_mb = freed_mb;
            if is_auto {
                guard.total_auto_ram_cleans = guard.total_auto_ram_cleans.saturating_add(1);
            }
        }
    }

    fn set_boost_state(&self, active: bool, game_name: Option<String>) {
        if let Ok(mut guard) = self.state.lock() {
            guard.auto_boost_active = active;
            guard.active_boost_game = game_name;
        }
    }
}

fn now_unix() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Trimming makes background apps reload from disk, which can stutter a running match, so with
/// smart cooldown on it only happens there when memory is nearly exhausted.
const IN_GAME_MIN_FREE_MB: u64 = 1024;
const IN_GAME_COOLDOWN_SECS: u64 = 180;
/// Look for newly installed games every 10 minutes (watcher ticks last 5 seconds).
const GAME_RESCAN_TICKS: u32 = 120;
/// Another program may briefly block a service, so keep retrying what could not be undone.
const RESTORE_RETRY_TICKS: u32 = 12;

fn ram_clean_due(
    settings: &AutomationSettings,
    in_game: bool,
    used_mb: u64,
    total_mb: u64,
    secs_since_last: i64,
) -> bool {
    if !settings.auto_ram_clean_enabled || total_mb == 0 {
        return false;
    }
    let (needed, cooldown) = if in_game && settings.in_game_smart_cooldown {
        (
            total_mb.saturating_sub(used_mb) < IN_GAME_MIN_FREE_MB,
            settings.ram_cooldown_secs.max(IN_GAME_COOLDOWN_SECS),
        )
    } else {
        (
            used_mb as f32 / total_mb as f32 * 100.0 >= settings.ram_threshold_percent as f32,
            settings.ram_cooldown_secs,
        )
    };
    needed && secs_since_last >= cooldown as i64
}

/// Restores all snapshots applied automatically by Auto-Boost (prefix `auto_`).
pub fn restore_auto_snapshots(store: &RollbackStore) -> usize {
    let Ok(entries) = store.list_active_by_category_prefix("auto_") else {
        return 0;
    };
    let mut restored = 0usize;
    for entry in entries {
        let ok = match entry.category.as_str() {
            "auto_power" => optimizer::restore_power_plan_guid(&entry.previous_value).is_ok(),
            "auto_windows" if entry.tweak_key == "game_mode" => entry
                .previous_value
                .parse::<u32>()
                .ok()
                .is_some_and(|v| optimizer::restore_game_mode_raw(v != 0).is_ok()),
            "auto_windows" if entry.tweak_key == "transparency" => entry
                .previous_value
                .parse::<u32>()
                .ok()
                .is_some_and(|v| optimizer::restore_transparency_raw(v != 0).is_ok()),
            "auto_service" => {
                services::restore_safe_service_raw(&entry.tweak_key, &entry.previous_value).is_ok()
            }
            _ => false,
        };
        if ok && store.mark_restored(entry.id).is_ok() {
            restored += 1;
        }
    }
    restored
}

/// Crash-recovery on startup: if no Riot game is running, revert any leftover `auto_*` snapshots.
pub fn recover_stale_auto_boost(monitor: &ProcessMonitor, store: &RollbackStore) {
    if let Ok(games) = monitor.detect_active_games() {
        if games.is_empty() {
            let restored = restore_auto_snapshots(store);
            if restored > 0 {
                let _ = store.log_event(
                    "AUTO_BOOST_RECOVERED",
                    &format!("Restored {restored} leftover auto-boost snapshots on startup"),
                );
            }
        }
    }
}

/// Starts a lightweight 5-second background watcher for Auto-Boost (Riot game launch/exit)
/// and Auto-RAM Working-Set trimming when RAM exceeds the user-configured threshold.
pub fn start_background_watcher(
    app: AppHandle,
    monitor: Arc<ProcessMonitor>,
    store: Arc<RollbackStore>,
    controller: Arc<AutomationController>,
    perf: Arc<PerfRecorder>,
) {
    let _ = std::thread::Builder::new()
        .name("riotboost-watcher".into())
        .spawn(move || {
            games::refresh_watched_games(&monitor, &store);
            let mut ticks = 0u32;
            loop {
                std::thread::sleep(Duration::from_secs(5));
                ticks = ticks.wrapping_add(1);

                let current = controller.status();
                let settings = current.settings;

                let mut in_game = false;
                if let Ok(games) = monitor.detect_active_games() {
                    in_game = !games.is_empty();
                    perf.set_active_game(games.first());
                    if settings.auto_boost_enabled && !current.auto_boost_active && in_game {
                        let game_name = games[0].name.clone();
                        let _ = optimizer::set_power_plan_with_category(
                            PowerPlanMode::HighPerformance,
                            &store,
                            "auto_power",
                        );
                        let _ =
                            optimizer::set_game_mode_with_category(true, &store, "auto_windows");
                        let _ = optimizer::set_transparency_with_category(
                            false,
                            &store,
                            "auto_windows",
                        );
                        if settings.auto_pause_services_on_game {
                            let _ = services::auto_pause_recommended_services(&store);
                        }
                        if let Ok(res) =
                            ram::trim_working_sets(&monitor, &store, "auto_game_launch")
                        {
                            controller.record_ram_clean(res.freed_mb, res.timestamp_unix, true);
                        }
                        controller.set_boost_state(true, Some(game_name));

                        if settings.auto_hide_on_game {
                            if let Some(window) = app.get_webview_window("main") {
                                let _ = window.hide();
                            }
                        }
                    } else if current.auto_boost_active && !in_game {
                        let _ = restore_auto_snapshots(&store);
                        controller.set_boost_state(false, None);
                    }
                }

                if settings.auto_ram_clean_enabled {
                    if let Ok((used_mb, total_mb, _)) = monitor.memory_usage_snapshot() {
                        let since_last = now_unix() - current.last_ram_clean_unix.unwrap_or(0);
                        if ram_clean_due(&settings, in_game, used_mb, total_mb, since_last) {
                            if let Ok(res) =
                                ram::trim_working_sets(&monitor, &store, "auto_threshold")
                            {
                                controller.record_ram_clean(res.freed_mb, res.timestamp_unix, true);
                            }
                        }
                    }
                }

                if !in_game && ticks % RESTORE_RETRY_TICKS == 0 {
                    restore_auto_snapshots(&store);
                }
                if !in_game && ticks % GAME_RESCAN_TICKS == 0 {
                    games::refresh_watched_games(&monitor, &store);
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn leaves_ram_alone_during_a_match_unless_nearly_exhausted() {
        let settings = AutomationSettings::default();
        let due = |in_game, used, since| ram_clean_due(&settings, in_game, used, 16_000, since);
        assert!(due(false, 13_000, 60));
        assert!(!due(false, 13_000, 30));
        assert!(!due(false, 8_000, 600));
        assert!(!due(true, 14_500, 600));
        assert!(due(true, 15_500, 600));
        assert!(!due(true, 15_500, 120));

        let mut plain = settings.clone();
        plain.in_game_smart_cooldown = false;
        assert!(ram_clean_due(&plain, true, 13_000, 16_000, 60));
        plain.auto_ram_clean_enabled = false;
        assert!(!ram_clean_due(&plain, true, 15_900, 16_000, 600));
    }
}
