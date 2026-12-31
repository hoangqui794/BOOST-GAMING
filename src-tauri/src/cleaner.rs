use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use crate::detector::ProcessMonitor;
use crate::error::{AppError, AppResult};
use crate::models::{CleanupSummary, CleanupTarget, JunkCategoryReport, StartupAppEntry};
use crate::rollback::RollbackStore;

#[cfg(windows)]
use winreg::{enums::*, RegKey};

const HEAVY_STARTUP_HINTS: &[&str] = &[
    "chrome",
    "msedge",
    "discord",
    "steam",
    "epicgames",
    "zalo",
    "teams",
    "spotify",
    "overwolf",
    "onedrive",
    "chatgpt",
    "claude",
    "riotclient",
];

fn target_directories(target: CleanupTarget) -> Vec<PathBuf> {
    let local_app_data = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    let sys_root = std::env::var_os("SystemRoot")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));

    match target {
        CleanupTarget::UserTemp => vec![std::env::temp_dir()],
        CleanupTarget::WindowsTemp => vec![sys_root.join("Temp")],
        CleanupTarget::RecycleBin => Vec::new(),
        CleanupTarget::CrashDumps => {
            let mut dirs = Vec::new();
            if let Some(lad) = local_app_data {
                dirs.push(lad.join("CrashDumps"));
                dirs.push(lad.join(r"Microsoft\Windows\WER\ReportArchive"));
                dirs.push(lad.join(r"Microsoft\Windows\WER\ReportQueue"));
                dirs.push(lad.join(r"TFT\Saved\Crashes"));
            }
            dirs
        }
        CleanupTarget::RiotLogs => {
            let mut dirs = vec![
                PathBuf::from(r"C:\Riot Games\League of Legends\Logs"),
                PathBuf::from(r"D:\Riot Games\League of Legends\Logs"),
                PathBuf::from(r"E:\Riot Games\League of Legends\Logs"),
            ];
            if let Some(lad) = local_app_data {
                dirs.push(lad.join(r"Riot Games\Riot Client\Logs"));
                dirs.push(lad.join(r"VALORANT\Saved\Logs"));
                dirs.push(lad.join(r"TFT\Saved\Logs"));
            }
            dirs
        }
        CleanupTarget::ShaderCache => {
            let mut dirs = Vec::new();
            if let Some(lad) = local_app_data {
                dirs.push(lad.join("D3DSCache"));
                dirs.push(lad.join(r"NVIDIA\DXCache"));
                dirs.push(lad.join(r"NVIDIA\GLCache"));
                dirs.push(lad.join(r"AMD\DxCache"));
            }
            dirs
        }
    }
}

/// Temporary files younger than this may belong to a running app or installer.
const MIN_TEMP_AGE: Duration = Duration::from_secs(24 * 60 * 60);

fn minimum_age(target: CleanupTarget) -> Duration {
    match target {
        CleanupTarget::UserTemp | CleanupTarget::WindowsTemp => MIN_TEMP_AGE,
        _ => Duration::ZERO,
    }
}

/// Uses the later of creation and modification: unpacked files keep their old modified date.
fn is_old_enough(meta: &fs::Metadata, min_age: Duration, now: SystemTime) -> bool {
    if min_age.is_zero() {
        return true;
    }
    let newest = [meta.modified().ok(), meta.created().ok()]
        .into_iter()
        .flatten()
        .max();
    newest.is_some_and(|time| now.duration_since(time).is_ok_and(|age| age >= min_age))
}

fn scan_dir_safe(root: &Path, current: &Path, min_age: Duration, depth: u8) -> (u64, u64) {
    if depth > 5 {
        return (0, 0);
    }
    let Ok(entries) = fs::read_dir(current) else {
        return (0, 0);
    };

    let now = SystemTime::now();
    let mut files = 0u64;
    let mut bytes = 0u64;

    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let Ok(canon) = fs::canonicalize(&path) else {
            continue;
        };
        if !canon.starts_with(root) || canon == root {
            continue;
        }
        if meta.is_file() {
            if !is_old_enough(&meta, min_age, now) {
                continue;
            }
            files = files.saturating_add(1);
            bytes = bytes.saturating_add(meta.len());
        } else if meta.is_dir() {
            let (f, b) = scan_dir_safe(root, &canon, min_age, depth + 1);
            files = files.saturating_add(f);
            bytes = bytes.saturating_add(b);
        }
    }

    (files, bytes)
}

fn clean_dir_safe(root: &Path, current: &Path, min_age: Duration, depth: u8) -> (u64, u64) {
    if depth > 5 {
        return (0, 0);
    }
    let Ok(entries) = fs::read_dir(current) else {
        return (0, 0);
    };

    let now = SystemTime::now();
    let mut files = 0u64;
    let mut bytes = 0u64;

    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let Ok(canon) = fs::canonicalize(&path) else {
            continue;
        };
        if !canon.starts_with(root) || canon == root {
            continue;
        }
        if meta.is_file() {
            if !is_old_enough(&meta, min_age, now) {
                continue;
            }
            let size = meta.len();
            if fs::remove_file(&canon).is_ok() {
                files = files.saturating_add(1);
                bytes = bytes.saturating_add(size);
            }
        } else if meta.is_dir() {
            let (f, b) = clean_dir_safe(root, &canon, min_age, depth + 1);
            files = files.saturating_add(f);
            bytes = bytes.saturating_add(b);
            if is_old_enough(&meta, min_age, now) {
                let _ = fs::remove_dir(&canon);
            }
        }
    }

    (files, bytes)
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn query_recycle_bin() -> (u64, u64) {
    use windows_sys::Win32::UI::Shell::{SHQueryRecycleBinW, SHQUERYRBINFO};

    let mut info = SHQUERYRBINFO {
        cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32,
        i64Size: 0,
        i64NumItems: 0,
    };

    // SAFETY: `info` is validly initialized with `cbSize` set to its exact byte size.
    // Passing null root path queries the Recycle Bin across all drives on Windows.
    let hr = unsafe { SHQueryRecycleBinW(std::ptr::null(), &mut info) };
    if hr != 0 {
        return (0, 0);
    }
    let items = info.i64NumItems.max(0) as u64;
    let bytes = info.i64Size.max(0) as u64;
    (items, bytes)
}

#[cfg(not(windows))]
fn query_recycle_bin() -> (u64, u64) {
    (0, 0)
}

#[cfg(windows)]
#[allow(unsafe_code)]
fn empty_recycle_bin() -> AppResult<(u64, u64)> {
    use windows_sys::Win32::UI::Shell::{
        SHEmptyRecycleBinW, SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND,
    };

    let (items, bytes) = query_recycle_bin();
    // Avoid calling SHEmptyRecycleBinW when already empty (Windows returns E_UNEXPECTED).
    if items == 0 && bytes == 0 {
        return Ok((0, 0));
    }

    // SAFETY: Passing null hwnd/root clears the Recycle Bin silently across all drives.
    // The user explicitly confirmed deletion in the UI before calling this command.
    let hr = unsafe {
        SHEmptyRecycleBinW(
            std::ptr::null_mut(),
            std::ptr::null(),
            SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND,
        )
    };
    if hr != 0 {
        return Err(AppError::Command(format!(
            "Không thể làm trống Thùng rác Windows (HRESULT 0x{hr:08X})."
        )));
    }
    Ok((items, bytes))
}

#[cfg(not(windows))]
fn empty_recycle_bin() -> AppResult<(u64, u64)> {
    Err(AppError::UnsupportedPlatform)
}

fn scan_target_stats(target: CleanupTarget) -> (u64, u64) {
    if matches!(target, CleanupTarget::RecycleBin) {
        return query_recycle_bin();
    }
    let mut total_files = 0u64;
    let mut total_bytes = 0u64;
    for dir in target_directories(target) {
        if !dir.is_dir() {
            continue;
        }
        if let Ok(canon_root) = fs::canonicalize(&dir) {
            let (f, b) = scan_dir_safe(&canon_root, &canon_root, minimum_age(target), 0);
            total_files = total_files.saturating_add(f);
            total_bytes = total_bytes.saturating_add(b);
        }
    }
    (total_files, total_bytes)
}

struct JunkSpec {
    id: CleanupTarget,
    label: &'static str,
    description: &'static str,
    recommended_default: bool,
    requires_game_closed: bool,
    warning: Option<&'static str>,
}

/// Scans all allow-listed Windows/Riot junk categories (read-only).
pub fn scan_junk_targets() -> Vec<JunkCategoryReport> {
    const SPECS: &[JunkSpec] = &[
        JunkSpec {
            id: CleanupTarget::UserTemp,
            label: "File tạm người dùng (%TEMP%)",
            description: "File tạm cũ hơn 24 giờ do ứng dụng để lại; bỏ qua file đang mở.",
            recommended_default: true,
            requires_game_closed: false,
            warning: None,
        },
        JunkSpec {
            id: CleanupTarget::WindowsTemp,
            label: "File tạm Windows (C:\\Windows\\Temp)",
            description:
                "File tạm hệ thống cũ hơn 24 giờ (một số file cần quyền Admin mới xóa được).",
            recommended_default: true,
            requires_game_closed: false,
            warning: None,
        },
        JunkSpec {
            id: CleanupTarget::RecycleBin,
            label: "Thùng rác Windows (Recycle Bin)",
            description: "Xóa toàn bộ các file đã bỏ vào Thùng rác trên các ổ đĩa.",
            recommended_default: false,
            requires_game_closed: false,
            warning: Some("Sẽ xóa vĩnh viễn toàn bộ file đang nằm trong Thùng rác."),
        },
        JunkSpec {
            id: CleanupTarget::CrashDumps,
            label: "Crash Dumps & Báo lỗi Windows",
            description: "Báo cáo lỗi ứng dụng cũ (CrashDumps / WER ReportArchive & ReportQueue).",
            recommended_default: true,
            requires_game_closed: false,
            warning: None,
        },
        JunkSpec {
            id: CleanupTarget::RiotLogs,
            label: "Nhật ký cũ Riot / Valorant / TFT / LoL",
            description: "Log cũ từ Riot Client, Valorant, Đấu Trường Chân Lý (TFT) và LoL.",
            recommended_default: true,
            requires_game_closed: true,
            warning: None,
        },
        JunkSpec {
            id: CleanupTarget::ShaderCache,
            label: "Shader Cache (DirectX / NVIDIA / AMD)",
            description: "Cache shader GPU cũ khi nghi ngờ bị lỗi đồ họa hoặc khựng khung hình.",
            recommended_default: false,
            requires_game_closed: true,
            warning: Some("Trận đầu sau khi dọn có thể khựng nhẹ vài giây để game tạo lại shader."),
        },
    ];

    SPECS
        .iter()
        .map(|spec| {
            let (file_count, bytes) = scan_target_stats(spec.id);
            JunkCategoryReport {
                id: spec.id,
                label: spec.label.to_string(),
                description: spec.description.to_string(),
                bytes,
                file_count,
                recommended_default: spec.recommended_default,
                requires_game_closed: spec.requires_game_closed,
                warning: spec.warning.map(str::to_string),
            }
        })
        .collect()
}

/// Cleans user-selected allow-listed cleanup targets safely and logs the summary.
pub fn clean_selected_targets(
    targets: Vec<CleanupTarget>,
    monitor: &ProcessMonitor,
    store: &RollbackStore,
) -> AppResult<CleanupSummary> {
    if targets.is_empty() {
        return Err(AppError::InvalidInput(
            "Hãy chọn ít nhất 1 mục để dọn.".into(),
        ));
    }

    let mut unique = Vec::new();
    let mut seen = HashSet::new();
    for t in targets {
        if seen.insert(t) {
            unique.push(t);
        }
    }

    let needs_game_closed = unique
        .iter()
        .any(|t| matches!(t, CleanupTarget::RiotLogs | CleanupTarget::ShaderCache));
    if needs_game_closed && !monitor.detect_active_games()?.is_empty() {
        return Err(AppError::GameRunning);
    }

    let mut total_files = 0u64;
    let mut total_bytes = 0u64;

    for target in &unique {
        match target {
            CleanupTarget::RecycleBin => {
                let (f, b) = empty_recycle_bin()?;
                total_files = total_files.saturating_add(f);
                total_bytes = total_bytes.saturating_add(b);
            }
            other => {
                for dir in target_directories(*other) {
                    if !dir.is_dir() {
                        continue;
                    }
                    if let Ok(canon_root) = fs::canonicalize(&dir) {
                        let (f, b) =
                            clean_dir_safe(&canon_root, &canon_root, minimum_age(*other), 0);
                        total_files = total_files.saturating_add(f);
                        total_bytes = total_bytes.saturating_add(b);
                    }
                }
            }
        }
    }

    let _ = store.log_event(
        "JUNK_CLEANED",
        &format!(
            "categories={}, files={total_files}, bytes={total_bytes}",
            unique.len()
        ),
    );

    let mb = total_bytes as f64 / (1024.0 * 1024.0);
    Ok(CleanupSummary {
        total_bytes_freed: total_bytes,
        total_files_removed: total_files,
        categories_cleaned: unique,
        message: format!("Đã dọn {total_files} mục (~{mb:.1} MB)."),
    })
}

pub fn is_heavy_startup_hint(name: &str, command: &str) -> bool {
    let n = name.to_ascii_lowercase();
    let c = command.to_ascii_lowercase();
    HEAVY_STARTUP_HINTS
        .iter()
        .any(|hint| n.contains(hint) || c.contains(hint))
}

#[cfg(windows)]
pub fn scan_startup_apps() -> Vec<StartupAppEntry> {
    let mut entries = Vec::new();
    let sources = [
        (
            HKEY_CURRENT_USER,
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            "User",
        ),
        (
            HKEY_LOCAL_MACHINE,
            r"Software\Microsoft\Windows\CurrentVersion\Run",
            "System",
        ),
    ];

    for (hive, subkey, scope) in sources {
        let root = RegKey::predef(hive);
        let Ok(key) = root.open_subkey_with_flags(subkey, KEY_READ) else {
            continue;
        };
        for item in key.enum_values().flatten() {
            let name = item.0;
            if name.trim().is_empty() {
                continue;
            }
            let Ok(command) = key.get_value::<String, _>(&name) else {
                continue;
            };
            let heavy_hint = is_heavy_startup_hint(&name, &command);
            entries.push(StartupAppEntry {
                name,
                command,
                scope: scope.to_string(),
                heavy_hint,
            });
        }
    }

    entries.sort_by(|a, b| {
        b.heavy_hint.cmp(&a.heavy_hint).then_with(|| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        })
    });
    entries
}

#[cfg(not(windows))]
pub fn scan_startup_apps() -> Vec<StartupAppEntry> {
    Vec::new()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    #[test]
    fn scans_and_cleans_isolated_temp_directory_safely() {
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("clock")
            .as_nanos();
        let root = std::env::temp_dir().join(format!("riotboost_cleaner_test_{nonce}"));
        let nested = root.join("sub");
        fs::create_dir_all(&nested).expect("create test dirs");
        fs::write(root.join("a.tmp"), vec![0u8; 100]).expect("write a");
        fs::write(nested.join("b.log"), vec![1u8; 250]).expect("write b");

        let canon = fs::canonicalize(&root).expect("canonicalize");
        let (found_files, found_bytes) = scan_dir_safe(&canon, &canon, Duration::ZERO, 0);
        assert_eq!(found_files, 2);
        assert_eq!(found_bytes, 350);

        let (removed_files, freed_bytes) = clean_dir_safe(&canon, &canon, Duration::ZERO, 0);
        assert_eq!(removed_files, 2);
        assert_eq!(freed_bytes, 350);

        let (after_files, _) = scan_dir_safe(&canon, &canon, Duration::ZERO, 0);
        assert_eq!(after_files, 0);
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn detects_heavy_startup_apps_accurately() {
        assert!(is_heavy_startup_hint("Discord", r"C:\Users\x\Discord.exe"));
        assert!(is_heavy_startup_hint(
            "MyApp",
            r"C:\Program Files\Steam\steam.exe"
        ));
        assert!(is_heavy_startup_hint("Zalo", r"C:\Zalo\Zalo.exe"));
        assert!(!is_heavy_startup_hint(
            "RealtekAudio",
            r"C:\Windows\System32\RtkAudUService64.exe"
        ));
    }

    #[test]
    fn rejects_empty_cleanup_selection() {
        let monitor = ProcessMonitor::new();
        let store = RollbackStore::open_in_memory().expect("in-memory db");
        let err = clean_selected_targets(vec![], &monitor, &store);
        assert!(matches!(err, Err(AppError::InvalidInput(_))));
    }

    #[cfg(windows)]
    #[test]
    fn keeps_temporary_files_from_the_last_day() {
        use std::os::windows::fs::FileTimesExt;

        let root = std::env::temp_dir().join(format!("riotboost-age-{}", std::process::id()));
        fs::create_dir_all(&root).expect("test dir");
        let root = fs::canonicalize(&root).expect("canonical");
        let old_time = SystemTime::now() - Duration::from_secs(48 * 60 * 60);
        let write = |name: &str, times: fs::FileTimes| {
            let file = fs::File::create(root.join(name)).expect("create");
            file.set_times(times).expect("times");
        };
        let old = fs::FileTimes::new().set_modified(old_time);
        write("old.tmp", old.set_created(old_time));
        // Just unpacked by an installer: old modified date, but created now.
        write("unpacked.dll", old);
        write("new.tmp", fs::FileTimes::new());

        assert_eq!(scan_dir_safe(&root, &root, MIN_TEMP_AGE, 0).0, 1);
        assert_eq!(clean_dir_safe(&root, &root, MIN_TEMP_AGE, 0).0, 1);
        assert!(!root.join("old.tmp").exists());
        assert!(root.join("unpacked.dll").exists() && root.join("new.tmp").exists());
        fs::remove_dir_all(&root).expect("cleanup");
    }
}
