#![deny(unsafe_code)]

pub mod automation;
pub mod autostart;
pub mod cleaner;
pub mod detector;
pub mod dns;
pub mod elevation;
pub mod error;
pub mod fps;
pub mod games;
pub mod graphics;
mod legacy;
pub mod models;
pub mod network;
pub mod optimizer;
pub mod perf;
pub mod ram;
pub mod rollback;
pub mod security;
pub mod services;
pub mod whitelist;

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{Manager, RunEvent, State, WindowEvent};

use automation::AutomationController;
use detector::ProcessMonitor;
use dns::AutoDns;
use elevation::AdminAction;
use error::{AppError, AppResult};
use games::GameScan;
use models::{
    ActionResult, AutoDnsStatus, AutomationSettings, AutomationStatus, CleanupSummary,
    CleanupTarget, DnsPreset, GameId, GraphicsOverview, GraphicsPreset, JunkCategoryReport,
    LivePingPoint, NetworkTweaksStatus, PingBenchmarkResult, PowerPlanMode, PreviewChange,
    RamCleanResult, RollbackEntry, SafeServiceId, SafeServiceInfo, StartupAppEntry, SystemMetrics,
};
use perf::{PerfRecorder, PerfReport};
use rollback::RollbackStore;
use security::{app_data_dir, is_elevated};

pub struct AppState {
    pub monitor: Arc<ProcessMonitor>,
    pub rollback: Arc<RollbackStore>,
    pub automation: Arc<AutomationController>,
    pub perf: Arc<PerfRecorder>,
    pub auto_dns: Arc<AutoDns>,
    /// Left over from before a restart as Administrator; handed to the UI once.
    pub startup_action: Mutex<Option<AdminAction>>,
}

#[tauri::command(async)]
fn get_system_metrics(state: State<'_, AppState>) -> AppResult<SystemMetrics> {
    let snap = state.monitor.snapshot()?;
    let mem_pct = if snap.total_mem_mb > 0 {
        (snap.used_mem_mb as f32 / snap.total_mem_mb as f32) * 100.0
    } else {
        0.0
    };
    Ok(SystemMetrics {
        cpu_usage_percent: (snap.cpu_usage * 10.0).round() / 10.0,
        total_memory_mb: snap.total_mem_mb,
        used_memory_mb: snap.used_mem_mb,
        memory_usage_percent: (mem_pct * 10.0).round() / 10.0,
        memory_breakdown: ram::read_memory_breakdown(),
        active_power_plan: optimizer::get_active_power_plan(),
        game_mode_enabled: optimizer::read_game_mode_enabled(),
        hags_enabled: graphics::read_hags_enabled(),
        transparency_enabled: optimizer::read_transparency_enabled(),
        is_elevated: is_elevated(),
        active_games: snap.active_games,
        background_hogs: snap.background,
        automation: state.automation.status(),
    })
}

#[tauri::command(async)]
fn trim_ram_now(state: State<'_, AppState>) -> AppResult<RamCleanResult> {
    let res = ram::trim_working_sets(&state.monitor, &state.rollback, "manual")?;
    state
        .automation
        .record_ram_clean(res.freed_mb, res.timestamp_unix, false);
    Ok(res)
}

#[tauri::command(async)]
fn close_background_app(
    process_name: String,
    state: State<'_, AppState>,
) -> AppResult<ActionResult> {
    let killed = state.monitor.close_background_app_group(&process_name)?;
    let _ = state.rollback.log_event(
        "APP_GROUP_CLOSED",
        &format!("process={process_name}, killed={killed}"),
    );
    Ok(ActionResult {
        ok: true,
        message: if killed > 0 {
            format!("Đã đóng {killed} tiến trình {process_name}.")
        } else {
            format!("Không có tiến trình {process_name} nào đang mở.")
        },
        bytes_freed: None,
        files_removed: Some(killed as u64),
        backup_id: None,
    })
}

#[tauri::command(async)]
fn update_automation_settings(
    settings: AutomationSettings,
    state: State<'_, AppState>,
) -> AppResult<AutomationStatus> {
    state.automation.update_settings(&state.rollback, settings)
}

#[tauri::command(async)]
fn benchmark_dns_servers() -> Vec<PingBenchmarkResult> {
    dns::benchmark()
}

#[tauri::command(async)]
fn get_auto_dns(state: State<'_, AppState>) -> AutoDnsStatus {
    state.auto_dns.status()
}

/// Turning it on also runs the first check, so the player sees a result right away.
#[tauri::command(async)]
fn set_auto_dns(enabled: bool, state: State<'_, AppState>) -> AppResult<ActionResult> {
    state.auto_dns.set_enabled(enabled, &state.rollback)?;
    if enabled {
        return state.auto_dns.check(&state.rollback);
    }
    Ok(ActionResult {
        ok: true,
        message: "Đã tắt tự đổi DNS, giữ nguyên DNS đang dùng.".into(),
        bytes_freed: None,
        files_removed: None,
        backup_id: None,
    })
}

#[tauri::command(async)]
fn probe_single_ping(preset: DnsPreset) -> LivePingPoint {
    network::probe_single_ping(preset)
}

#[tauri::command(async)]
fn get_network_tweaks_status() -> NetworkTweaksStatus {
    network::read_network_tweaks_status()
}

#[tauri::command(async)]
fn toggle_game_qos(enabled: bool, state: State<'_, AppState>) -> AppResult<ActionResult> {
    network::set_game_qos_policy(enabled, &state.rollback)
}

#[tauri::command(async)]
fn toggle_network_low_latency(
    enabled: bool,
    state: State<'_, AppState>,
) -> AppResult<ActionResult> {
    network::set_network_low_latency_tweaks(enabled, &state.rollback)
}

#[tauri::command(async)]
fn flush_dns_cache(state: State<'_, AppState>) -> AppResult<ActionResult> {
    network::flush_dns(&state.rollback)
}

#[tauri::command(async)]
fn switch_dns_preset(preset: DnsPreset, state: State<'_, AppState>) -> AppResult<ActionResult> {
    network::apply_dns_preset(preset, &state.rollback)
}

#[tauri::command(async)]
fn switch_power_plan(mode: PowerPlanMode, state: State<'_, AppState>) -> AppResult<ActionResult> {
    optimizer::set_power_plan(mode, &state.rollback)
}

#[tauri::command(async)]
fn toggle_game_mode(enabled: bool, state: State<'_, AppState>) -> AppResult<ActionResult> {
    optimizer::set_game_mode_enabled(enabled, &state.rollback)
}

#[tauri::command(async)]
fn toggle_transparency(enabled: bool, state: State<'_, AppState>) -> AppResult<ActionResult> {
    optimizer::set_transparency_enabled(enabled, &state.rollback)
}

#[tauri::command(async)]
fn scan_junk_targets() -> Vec<JunkCategoryReport> {
    cleaner::scan_junk_targets()
}

#[tauri::command(async)]
fn clean_selected_targets(
    targets: Vec<CleanupTarget>,
    state: State<'_, AppState>,
) -> AppResult<CleanupSummary> {
    cleaner::clean_selected_targets(targets, &state.monitor, &state.rollback)
}

#[tauri::command(async)]
fn scan_startup_apps() -> Vec<StartupAppEntry> {
    cleaner::scan_startup_apps()
}

#[tauri::command(async)]
fn list_safe_services() -> Vec<SafeServiceInfo> {
    services::list_safe_services()
}

#[tauri::command(async)]
fn set_safe_service_running(
    id: SafeServiceId,
    running: bool,
    state: State<'_, AppState>,
) -> AppResult<ActionResult> {
    services::set_safe_service_running(id, running, &state.rollback, "service")
}

#[tauri::command(async)]
fn get_graphics_overview() -> GraphicsOverview {
    graphics::get_graphics_overview()
}

#[tauri::command(async)]
fn apply_high_perf_gpu_for_game(
    game: GameId,
    state: State<'_, AppState>,
) -> AppResult<ActionResult> {
    graphics::apply_high_perf_gpu_for_game(game, &state.rollback)
}

#[tauri::command(async)]
fn apply_game_graphics_preset(
    game: GameId,
    preset: GraphicsPreset,
    state: State<'_, AppState>,
) -> AppResult<ActionResult> {
    if state.monitor.is_game_running(game)? {
        return Err(AppError::GameRunning);
    }
    graphics::apply_graphics_preset(game, preset, &state.rollback)
}

#[tauri::command(async)]
fn scan_installed_games(state: State<'_, AppState>) -> AppResult<GameScan> {
    let games = games::refresh_watched_games(&state.monitor, &state.rollback);
    games::record_scan(games, &state.rollback)
}

#[tauri::command(async)]
fn set_game_boost(name: String, enabled: bool, state: State<'_, AppState>) -> AppResult<()> {
    games::set_game_boost(&name, enabled, &state.monitor, &state.rollback)
}

#[tauri::command(async)]
fn raise_tft_frame_cap(state: State<'_, AppState>) -> AppResult<ActionResult> {
    if state.monitor.is_game_running(GameId::TeamfightTactics)? {
        return Err(AppError::GameRunning);
    }
    graphics::raise_tft_frame_cap(&state.rollback)
}

#[tauri::command(async)]
fn get_performance_report(state: State<'_, AppState>) -> AppResult<PerfReport> {
    state.perf.report(&state.rollback)
}

#[tauri::command(async)]
fn set_fps_meter(enabled: bool, riot_games: bool, state: State<'_, AppState>) -> AppResult<()> {
    state
        .perf
        .set_fps_meter(enabled, riot_games, &state.rollback)
}

/// Stores the FPS the player read from the in-game counter. `None` clears it.
#[tauri::command(async)]
fn set_session_fps(id: i64, fps: Option<u32>, state: State<'_, AppState>) -> AppResult<()> {
    if fps.is_some_and(|value| !(1..=1000).contains(&value)) {
        return Err(AppError::InvalidInput("FPS phải từ 1 đến 1000.".into()));
    }
    state.rollback.set_perf_session_fps(id, fps)
}

#[tauri::command(async)]
fn get_rollback_entries(state: State<'_, AppState>) -> AppResult<Vec<RollbackEntry>> {
    state.rollback.list_active()
}

#[tauri::command(async)]
fn restore_all_snapshots(state: State<'_, AppState>) -> AppResult<ActionResult> {
    let entries = state.rollback.list_active()?;
    let mut restored = 0usize;

    for entry in entries {
        match entry.category.as_str() {
            "power" | "auto_power" => {
                if optimizer::restore_power_plan_guid(&entry.previous_value).is_ok() {
                    state.rollback.mark_restored(entry.id)?;
                    restored += 1;
                }
            }
            "windows" | "auto_windows" if entry.tweak_key == "game_mode" => {
                if let Ok(val) = entry.previous_value.parse::<u32>() {
                    if optimizer::restore_game_mode_raw(val != 0).is_ok() {
                        state.rollback.mark_restored(entry.id)?;
                        restored += 1;
                    }
                }
            }
            "windows" | "auto_windows" if entry.tweak_key == "transparency" => {
                if let Ok(val) = entry.previous_value.parse::<u32>() {
                    if optimizer::restore_transparency_raw(val != 0).is_ok() {
                        state.rollback.mark_restored(entry.id)?;
                        restored += 1;
                    }
                }
            }
            "network_dns" => {
                if network::restore_adapter_dns(&entry.tweak_key, &entry.previous_value).is_ok() {
                    state.rollback.mark_restored(entry.id)?;
                    restored += 1;
                }
            }
            "network_qos" => {
                if network::remove_game_qos_policy_raw().is_ok() {
                    state.rollback.mark_restored(entry.id)?;
                    restored += 1;
                }
            }
            "network_throttling" => {
                if network::restore_network_throttling_raw(&entry.previous_value).is_ok() {
                    state.rollback.mark_restored(entry.id)?;
                    restored += 1;
                }
            }
            "network_tcp" => {
                if network::restore_tcp_interface_raw(&entry.tweak_key, &entry.previous_value)
                    .is_ok()
                {
                    state.rollback.mark_restored(entry.id)?;
                    restored += 1;
                }
            }
            "service" | "auto_service" => {
                if services::restore_safe_service_raw(&entry.tweak_key, &entry.previous_value)
                    .is_ok()
                {
                    state.rollback.mark_restored(entry.id)?;
                    restored += 1;
                }
            }
            "graphics_gpu" => {
                if graphics::restore_gpu_preference_raw(&entry.tweak_key, &entry.previous_value)
                    .is_ok()
                {
                    state.rollback.mark_restored(entry.id)?;
                    restored += 1;
                }
            }
            "graphics_config" => {
                if let Some((game_key, idx_str)) = entry.tweak_key.split_once(':') {
                    if matches!(
                        game_key,
                        "valorant" | "league_of_legends" | "teamfight_tactics"
                    ) && idx_str.chars().all(|c| c.is_ascii_digit())
                    {
                        if let Ok(base_dir) = app_data_dir() {
                            let backup_dir = base_dir.join("backups");
                            let backup_file =
                                backup_dir.join(format!("{game_key}-{idx_str}.ini.bak"));
                            let target = PathBuf::from(&entry.previous_value);
                            let target_name_ok = target
                                .file_name()
                                .and_then(|n| n.to_str())
                                .is_some_and(|n| {
                                    n.eq_ignore_ascii_case("game.cfg")
                                        || n.eq_ignore_ascii_case("GameUserSettings.ini")
                                });
                            let target_not_symlink = std::fs::symlink_metadata(&target)
                                .map(|m| !m.file_type().is_symlink())
                                .unwrap_or(false);
                            if target_name_ok
                                && target_not_symlink
                                && backup_file.is_file()
                                && target.is_file()
                                && security::ensure_contained_no_symlink(&backup_dir, &backup_file)
                                    .is_ok()
                            {
                                if let Ok(content) = std::fs::read_to_string(&backup_file) {
                                    if security::safe_atomic_write(&target, &content).is_ok() {
                                        state.rollback.mark_restored(entry.id)?;
                                        restored += 1;
                                    }
                                }
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    }

    Ok(ActionResult {
        ok: true,
        message: format!("Đã khôi phục {restored} thay đổi về trạng thái trước đó."),
        bytes_freed: None,
        files_removed: None,
        backup_id: None,
    })
}

#[tauri::command(async)]
fn preview_all_changes() -> Vec<PreviewChange> {
    let mut list = optimizer::optimizer_preview_changes();
    list.extend(network::network_preview_changes());
    list
}

#[tauri::command(async)]
fn get_protected_process_list() -> Vec<&'static str> {
    whitelist::PROTECTED_PROCESSES.to_vec()
}

/// Runs off the main thread because the UAC prompt blocks until the user answers.
#[tauri::command(async)]
fn relaunch_as_admin(then: Option<AdminAction>, app: tauri::AppHandle) -> AppResult<()> {
    elevation::start_elevated_copy(then, false)?;
    app.exit(0);
    Ok(())
}

/// The action the user asked for just before the app restarted as Administrator.
#[tauri::command(async)]
fn take_startup_action(state: State<'_, AppState>) -> AppResult<Option<AdminAction>> {
    let action = state
        .startup_action
        .lock()
        .map_err(|_| AppError::StateLock)?
        .take();
    Ok(action.filter(|_| is_elevated()))
}

#[tauri::command(async)]
fn get_autostart() -> bool {
    autostart::is_enabled()
}

#[tauri::command(async)]
fn set_autostart(enabled: bool) -> AppResult<()> {
    autostart::set_enabled(enabled)
}

#[tauri::command(async)]
fn get_always_admin(state: State<'_, AppState>) -> bool {
    elevation::always_admin(&state.rollback)
}

#[tauri::command(async)]
fn set_always_admin(enabled: bool, state: State<'_, AppState>) -> AppResult<()> {
    elevation::set_always_admin(&state.rollback, enabled)
}

fn setup_tray(app: &tauri::App) -> tauri::Result<()> {
    let show_item = MenuItem::with_id(app, "show", "Mở ZapBoost", true, None::<&str>)?;
    let quit_item = MenuItem::with_id(app, "quit", "Thoát hoàn toàn", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&show_item, &quit_item])?;

    let mut builder = TrayIconBuilder::new()
        .menu(&menu)
        .tooltip("ZapBoost")
        .on_menu_event(|app, event| match event.id.as_ref() {
            "show" => {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}

pub fn run() {
    elevation::wait_for_replaced_instance();

    let data_dir = app_data_dir().expect("failed to initialize ZapBoost data directory");
    legacy::import_data(&data_dir);
    let db_path = data_dir.join("state.db");
    let rollback =
        Arc::new(RollbackStore::open(&db_path).expect("failed to initialize rollback database"));
    if elevation::elevate_at_start(&rollback) {
        return;
    }
    let monitor = Arc::new(ProcessMonitor::new());
    let automation = Arc::new(AutomationController::new(&rollback));

    let perf = Arc::new(PerfRecorder::new(&rollback));
    let auto_dns = Arc::new(AutoDns::new(&rollback));

    let watcher_dns = Arc::clone(&auto_dns);

    let watcher_perf = Arc::clone(&perf);
    let watcher_monitor = Arc::clone(&monitor);
    let watcher_rollback = Arc::clone(&rollback);
    let watcher_automation = Arc::clone(&automation);

    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            if let Some(window) = app.get_webview_window("main") {
                let _ = window.show();
                let _ = window.set_focus();
            }
        }))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .plugin(tauri_plugin_process::init())
        .manage(AppState {
            monitor,
            rollback,
            automation,
            perf,
            auto_dns,
            startup_action: Mutex::new(elevation::startup_action()),
        })
        .setup(move |app| {
            setup_tray(app)?;
            // The window is created hidden, so a start at sign-in never flashes on screen.
            if !autostart::started_minimized() {
                if let Some(window) = app.get_webview_window("main") {
                    let _ = window.show();
                    let _ = window.set_focus();
                }
            }
            automation::recover_stale_auto_boost(&watcher_monitor, &watcher_rollback);
            perf::start_recorder(Arc::clone(&watcher_perf), Arc::clone(&watcher_rollback));
            dns::start_auto_dns(watcher_dns, Arc::clone(&watcher_rollback));
            automation::start_background_watcher(
                app.handle().clone(),
                watcher_monitor,
                watcher_rollback,
                watcher_automation,
                watcher_perf,
            );
            Ok(())
        })
        .on_window_event(|window, event| {
            // Minimize to tray instead of quitting so background monitoring stays light and clean.
            if let WindowEvent::CloseRequested { api, .. } = event {
                let _ = window.hide();
                api.prevent_close();
            }
        })
        .invoke_handler(tauri::generate_handler![
            get_system_metrics,
            trim_ram_now,
            close_background_app,
            update_automation_settings,
            benchmark_dns_servers,
            get_auto_dns,
            set_auto_dns,
            probe_single_ping,
            get_network_tweaks_status,
            toggle_game_qos,
            toggle_network_low_latency,
            flush_dns_cache,
            switch_dns_preset,
            switch_power_plan,
            toggle_game_mode,
            toggle_transparency,
            scan_junk_targets,
            clean_selected_targets,
            scan_startup_apps,
            list_safe_services,
            set_safe_service_running,
            get_graphics_overview,
            apply_high_perf_gpu_for_game,
            apply_game_graphics_preset,
            get_rollback_entries,
            restore_all_snapshots,
            preview_all_changes,
            get_protected_process_list,
            relaunch_as_admin,
            take_startup_action,
            get_autostart,
            set_autostart,
            get_always_admin,
            set_always_admin,
            scan_installed_games,
            set_game_boost,
            raise_tft_frame_cap,
            get_performance_report,
            set_session_fps,
            set_fps_meter,
        ])
        .build(tauri::generate_context!())
        .expect("error while starting ZapBoost")
        .run(|app, event| {
            // Never leave the PC in its boosted state once nobody is there to undo it.
            if let RunEvent::Exit = event {
                let state = app.state::<AppState>();
                state.perf.finish(&state.rollback);
                automation::restore_auto_snapshots(&state.rollback);
            }
        });
}
