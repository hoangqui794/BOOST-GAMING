use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Mutex;
use sysinfo::{ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

use crate::error::{AppError, AppResult};
use crate::games::{is_inside, WatchedGame};
use crate::models::{DetectedGame, GameId, ProcessSummary};
use crate::security::{is_safe_process_name, run_system_binary, SystemBinary};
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
    /// Installed games outside Riot's; Riot's own are recognised by process name.
    watched_games: Mutex<Vec<WatchedGame>>,
}

const RIOT_GAMES: [GameId; 3] = [
    GameId::Valorant,
    GameId::TeamfightTactics,
    GameId::LeagueOfLegends,
];

/// Launchers and helpers idle well below this; actual games do not.
const MIN_GAME_MEMORY_MB: u64 = 100;

/// Programs shipped inside a game's folder that may outlive the game itself.
fn is_helper_process(lower_name: &str) -> bool {
    [
        "launcher",
        "crash",
        "setup",
        "unins",
        "redist",
        "update",
        "easyanticheat",
        "beservice",
        "eadesktop",
    ]
    .iter()
    .any(|part| lower_name.contains(part))
}

/// Uses `taskkill` by its full path. `Process::kill` looks it up by name, which Windows answers
/// from the program's own folder first.
fn end_process(pid: u32) -> bool {
    run_system_binary(SystemBinary::TaskKill, &["/F", "/PID", &pid.to_string()])
        .is_ok_and(|output| output.status.success())
}

struct RunningProcess<'a> {
    pid: u32,
    name: &'a str,
    exe: Option<&'a Path>,
    memory_mb: u64,
    cpu_percent: f32,
}

/// The boosted game this process belongs to, if any.
fn watched_owner<'a>(exe: Option<&Path>, watched: &'a [WatchedGame]) -> Option<&'a WatchedGame> {
    let exe = exe?;
    watched
        .iter()
        .find(|game| game.boost && is_inside(exe, &game.dir))
}

/// Lists running games: Riot's first, then others by memory, one entry per game.
fn find_running_games<'a>(
    processes: impl Iterator<Item = RunningProcess<'a>>,
    watched: &[WatchedGame],
) -> Vec<DetectedGame> {
    let mut games: Vec<DetectedGame> = Vec::new();
    for process in processes {
        let lower = process.name.to_ascii_lowercase();
        let riot = RIOT_GAMES
            .into_iter()
            .find(|id| id.process_name().eq_ignore_ascii_case(process.name));
        let name = match riot {
            Some(id) => id.display_name().to_string(),
            None => {
                if process.memory_mb < MIN_GAME_MEMORY_MB || is_helper_process(&lower) {
                    continue;
                }
                match watched_owner(process.exe, watched) {
                    Some(game) => game.name.clone(),
                    None => continue,
                }
            }
        };
        let found = DetectedGame {
            id: riot,
            name,
            process_name: process.name.to_string(),
            pid: process.pid,
            memory_mb: process.memory_mb,
            cpu_percent: process.cpu_percent,
        };
        // Some games run several processes; the largest one is the game proper.
        match games.iter_mut().find(|game| game.name == found.name) {
            Some(kept) if kept.memory_mb < found.memory_mb => *kept = found,
            Some(_) => {}
            None => games.push(found),
        }
    }
    games.sort_by_key(|game| (game.id.is_none(), std::cmp::Reverse(game.memory_mb)));
    games
}

fn running_games(sys: &System, watched: &[WatchedGame]) -> Vec<DetectedGame> {
    let names: Vec<_> = sys
        .processes()
        .iter()
        .map(|(pid, process)| (pid, process, process.name().to_string_lossy()))
        .collect();
    find_running_games(
        names.iter().map(|(pid, process, name)| RunningProcess {
            pid: pid.as_u32(),
            name,
            exe: process.exe(),
            memory_mb: process.memory() / (1024 * 1024),
            cpu_percent: process.cpu_usage(),
        }),
        watched,
    )
}

impl ProcessMonitor {
    pub fn new() -> Self {
        let mut sys = System::new_all();
        sys.refresh_cpu_usage();
        Self {
            sys: Mutex::new(sys),
            watched_games: Mutex::default(),
        }
    }

    pub fn set_watched_games(&self, games: Vec<WatchedGame>) {
        if let Ok(mut guard) = self.watched_games.lock() {
            *guard = games;
        }
    }

    fn watched_games(&self) -> AppResult<Vec<WatchedGame>> {
        Ok(self
            .watched_games
            .lock()
            .map_err(|_| AppError::StateLock)?
            .clone())
    }

    pub fn snapshot(&self) -> AppResult<MonitorSnapshot> {
        let watched = self.watched_games()?;
        let mut sys = self.sys.lock().map_err(|_| AppError::StateLock)?;
        sys.refresh_cpu_usage();
        sys.refresh_memory();
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .with_exe(UpdateKind::OnlyIfNotSet),
        );

        let cpu_usage = sys.global_cpu_usage();
        let total_mem_mb = sys.total_memory() / (1024 * 1024);
        let used_mem_mb = sys.used_memory() / (1024 * 1024);

        let active_games = running_games(&sys, &watched);
        let mut grouped: BTreeMap<String, ProcessSummary> = BTreeMap::new();

        for (pid, proc_info) in sys.processes() {
            let name = proc_info.name().to_string_lossy().to_string();
            let lower = name.to_ascii_lowercase();
            let memory_mb = proc_info.memory() / (1024 * 1024);
            let cpu_percent = proc_info.cpu_usage();

            // A game being played is not a background app to close.
            if is_protected_process(&name) || watched_owner(proc_info.exe(), &watched).is_some() {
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
        let watched = self.watched_games()?;
        let mut sys = self.sys.lock().map_err(|_| AppError::StateLock)?;
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_memory()
                .with_exe(UpdateKind::OnlyIfNotSet),
        );
        Ok(running_games(&sys, &watched))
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
    /// Strictly excludes protected Riot/Vanguard/Windows processes, installed games and
    /// ZapBoost itself.
    pub fn list_trimmable_pids(&self, min_memory_mb: u64) -> AppResult<Vec<u32>> {
        let watched = self.watched_games()?;
        let mut sys = self.sys.lock().map_err(|_| AppError::StateLock)?;
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_memory()
                .with_exe(UpdateKind::OnlyIfNotSet),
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
            let is_game = proc_info
                .exe()
                .is_some_and(|exe| watched.iter().any(|game| is_inside(exe, &game.dir)));
            if is_game {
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
            ProcessRefreshKind::nothing().with_memory(),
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
                if end_process(pid.as_u32()) {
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
            ProcessRefreshKind::nothing().with_memory(),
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

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn recognises_any_installed_game_by_its_folder() {
        let watched = [
            WatchedGame {
                name: "Goose Goose Duck".into(),
                dir: PathBuf::from(r"C:\Steam\common\Goose Goose Duck"),
                boost: true,
            },
            WatchedGame {
                name: "Muted".into(),
                dir: PathBuf::from(r"C:\Steam\common\Muted"),
                boost: false,
            },
        ];
        let process = |pid, name, exe, memory_mb| RunningProcess {
            pid,
            name,
            exe: Some(Path::new(exe)),
            memory_mb,
            cpu_percent: 0.0,
        };
        let dir = r"C:\Steam\common\Goose Goose Duck";
        let paths = [
            format!(r"{dir}\GGDLauncher.exe"),
            format!(r"{dir}\UnityCrashHandler64.exe"),
            format!(r"{dir}\bin\worker.exe"),
            format!(r"{dir}\Goose Goose Duck.exe"),
        ];
        let find = |list: Vec<RunningProcess>| -> Vec<(String, u32)> {
            find_running_games(list.into_iter(), &watched)
                .into_iter()
                .map(|game| (game.name, game.pid))
                .collect()
        };

        // Launcher, crash handler, tiny helper, muted game and unrelated app are not games.
        assert!(find(vec![
            process(1, "GGDLauncher.exe", paths[0].as_str(), 300),
            process(2, "UnityCrashHandler64.exe", paths[1].as_str(), 300),
            process(3, "worker.exe", paths[2].as_str(), 20),
            process(4, "Muted.exe", r"C:\Steam\common\Muted\Muted.exe", 900),
            process(5, "chrome.exe", r"C:\Chrome\chrome.exe", 900),
        ])
        .is_empty());

        // One entry per game (its largest process), with Riot games listed first.
        let found = find(vec![
            process(6, "worker.exe", paths[2].as_str(), 150),
            process(7, "Goose Goose Duck.exe", paths[3].as_str(), 1500),
            process(8, "valorant-win64-shipping.exe", r"C:\x.exe", 50),
        ]);
        assert_eq!(
            found,
            [
                ("Valorant".to_string(), 8),
                ("Goose Goose Duck".to_string(), 7)
            ]
        );
    }
}
