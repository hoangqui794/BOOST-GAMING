use std::collections::BTreeMap;
use std::sync::Mutex;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System};

use crate::error::{AppError, AppResult};
use crate::models::{DetectedGame, GameId, ProcessSummary};
use crate::security::is_safe_process_name;
use crate::whitelist::{is_gpu_accel_hint, is_protected_process};

pub struct MonitorSnapshot {
    pub cpu_usage: f32,
    pub total_mem_mb: u64,
    pub used_mem_mb: u64,
    pub active_games: Vec<DetectedGame>,
    pub background: Vec<ProcessSummary>,
}

pub struct ProcessMonitor {
    sys: Mutex<System>,
}

impl ProcessMonitor {
    pub fn new() -> Self {
        let mut sys = System::new_all();
        sys.refresh_cpu_usage();
        Self {
            sys: Mutex::new(sys),
        }
    }

    pub fn snapshot(&self) -> AppResult<MonitorSnapshot> {
        let mut sys = self.sys.lock().map_err(|_| AppError::StateLock)?;
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::everything(),
        );

        let cpu_usage = sys.global_cpu_usage();
        let total_mem_mb = sys.total_memory() / (1024 * 1024);
        let used_mem_mb = sys.used_memory() / (1024 * 1024);

        let mut active_games = Vec::new();
        let mut grouped: BTreeMap<String, ProcessSummary> = BTreeMap::new();

        for (pid, proc_info) in sys.processes() {
            let name = proc_info.name().to_string_lossy().to_string();
            let lower = name.to_ascii_lowercase();
            let memory_mb = proc_info.memory() / (1024 * 1024);
            let cpu_percent = proc_info.cpu_usage();

            if lower == GameId::Valorant.process_name().to_ascii_lowercase() {
                active_games.push(DetectedGame {
                    id: GameId::Valorant,
                    name: GameId::Valorant.display_name().to_string(),
                    process_name: name.clone(),
                    pid: pid.as_u32(),
                    memory_mb,
                    cpu_percent,
                });
            } else if lower == GameId::TeamfightTactics.process_name().to_ascii_lowercase() {
                active_games.push(DetectedGame {
                    id: GameId::TeamfightTactics,
                    name: GameId::TeamfightTactics.display_name().to_string(),
                    process_name: name.clone(),
                    pid: pid.as_u32(),
                    memory_mb,
                    cpu_percent,
                });
            } else if lower == GameId::LeagueOfLegends.process_name().to_ascii_lowercase() {
                active_games.push(DetectedGame {
                    id: GameId::LeagueOfLegends,
                    name: GameId::LeagueOfLegends.display_name().to_string(),
                    process_name: name.clone(),
                    pid: pid.as_u32(),
                    memory_mb,
                    cpu_percent,
                });
            }

            let protected = is_protected_process(&name);
            if protected {
                continue;
            }
            let gpu_hint = is_gpu_accel_hint(&name);

            // Group multi-process apps (Chrome, headless browsers, Electron) by executable name
            // so their combined RAM impact is visible instead of hidden under per-PID thresholds.
            grouped
                .entry(lower)
                .and_modify(|entry| {
                    entry.process_count += 1;
                    entry.memory_mb = entry.memory_mb.saturating_add(memory_mb);
                    entry.cpu_percent += cpu_percent;
                })
                .or_insert_with(|| ProcessSummary {
                    pid: pid.as_u32(),
                    name,
                    process_count: 1,
                    memory_mb,
                    cpu_percent,
                    protected: false,
                    gpu_accel_hint: gpu_hint,
                });
        }

        let mut background: Vec<ProcessSummary> = grouped
            .into_values()
            .filter(|p| p.memory_mb >= 150 || p.gpu_accel_hint)
            .collect();

        // Sort heaviest combined RAM consumers first, cap list to keep UI snappy.
        background.sort_by_key(|a| std::cmp::Reverse(a.memory_mb));
        background.truncate(15);

        Ok(MonitorSnapshot {
            cpu_usage,
            total_mem_mb,
            used_mem_mb,
            active_games,
            background,
        })
    }

    pub fn detect_active_games(&self) -> AppResult<Vec<DetectedGame>> {
        let mut sys = self.sys.lock().map_err(|_| AppError::StateLock)?;
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::everything().without_cpu(),
        );
        let val_name = GameId::Valorant.process_name().to_ascii_lowercase();
        let tft_name = GameId::TeamfightTactics.process_name().to_ascii_lowercase();
        let lol_name = GameId::LeagueOfLegends.process_name().to_ascii_lowercase();
        let mut games = Vec::new();

        for (pid, proc_info) in sys.processes() {
            let name = proc_info.name().to_string_lossy().to_string();
            let lower = name.to_ascii_lowercase();
            let memory_mb = proc_info.memory() / (1024 * 1024);
            if lower == val_name {
                games.push(DetectedGame {
                    id: GameId::Valorant,
                    name: GameId::Valorant.display_name().to_string(),
                    process_name: name,
                    pid: pid.as_u32(),
                    memory_mb,
                    cpu_percent: 0.0,
                });
            } else if lower == tft_name {
                games.push(DetectedGame {
                    id: GameId::TeamfightTactics,
                    name: GameId::TeamfightTactics.display_name().to_string(),
                    process_name: name,
                    pid: pid.as_u32(),
                    memory_mb,
                    cpu_percent: 0.0,
                });
            } else if lower == lol_name {
                games.push(DetectedGame {
                    id: GameId::LeagueOfLegends,
                    name: GameId::LeagueOfLegends.display_name().to_string(),
                    process_name: name,
                    pid: pid.as_u32(),
                    memory_mb,
                    cpu_percent: 0.0,
                });
            }
        }
        Ok(games)
    }

    pub fn memory_usage_snapshot(&self) -> AppResult<(u64, u64, f32)> {
        let mut sys = self.sys.lock().map_err(|_| AppError::StateLock)?;
        sys.refresh_memory();
        let total_mb = sys.total_memory() / (1024 * 1024);
        let used_mb = sys.used_memory() / (1024 * 1024);
        let pct = if total_mb > 0 {
            (used_mb as f32 / total_mb as f32) * 100.0
        } else {
            0.0
        };
        Ok((used_mb, total_mb, pct))
    }

    /// Returns PIDs eligible for safe working-set trimming.
    /// Strictly excludes protected Riot/Vanguard/Windows processes and RiotBoost itself.
    pub fn list_trimmable_pids(&self, min_memory_mb: u64) -> AppResult<Vec<u32>> {
        let mut sys = self.sys.lock().map_err(|_| AppError::StateLock)?;
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::everything().without_cpu(),
        );
        let self_pid = std::process::id();
        let mut pids = Vec::new();
        for (pid, proc_info) in sys.processes() {
            let pid_u32 = pid.as_u32();
            if pid_u32 == self_pid {
                continue;
            }
            let name = proc_info.name().to_string_lossy();
            if is_protected_process(&name) {
                continue;
            }
            let memory_mb = proc_info.memory() / (1024 * 1024);
            if memory_mb >= min_memory_mb {
                pids.push(pid_u32);
            }
        }
        Ok(pids)
    }

    /// Safely terminates all instances of a user-confirmed non-protected background app.
    pub fn close_background_app_group(&self, process_name: &str) -> AppResult<usize> {
        if !is_safe_process_name(process_name) {
            return Err(AppError::InvalidInput(
                "Tên tiến trình không hợp lệ.".into(),
            ));
        }
        if is_protected_process(process_name) {
            return Err(AppError::PolicyBlocked(
                "Không thể đóng tiến trình được bảo vệ (Riot/Windows).".into(),
            ));
        }

        let target_lower = process_name.trim().to_ascii_lowercase();
        let self_pid = std::process::id();
        let mut sys = self.sys.lock().map_err(|_| AppError::StateLock)?;
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::everything().without_cpu(),
        );

        let mut killed = 0usize;
        for (pid, proc_info) in sys.processes() {
            if pid.as_u32() == self_pid {
                continue;
            }
            let name = proc_info.name().to_string_lossy();
            if name.to_ascii_lowercase() == target_lower {
                if is_protected_process(&name) {
                    continue;
                }
                if proc_info.kill() {
                    killed += 1;
                }
            }
        }
        Ok(killed)
    }

    pub fn is_game_running(&self, game: GameId) -> AppResult<bool> {
        let mut sys = self.sys.lock().map_err(|_| AppError::StateLock)?;
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::everything().without_cpu(),
        );
        let target = game.process_name().to_ascii_lowercase();
        let found = sys.processes().values().any(|p| {
            let lower = p.name().to_string_lossy().to_ascii_lowercase();
            lower == target || (game == GameId::TeamfightTactics && lower == "tftclient.exe")
        });
        Ok(found)
    }
}

impl Default for ProcessMonitor {
    fn default() -> Self {
        Self::new()
    }
}
