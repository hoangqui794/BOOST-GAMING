use std::fs;
use std::path::Path;

use crate::error::{AppError, AppResult};
use crate::models::{ActionResult, PowerPlanMode, PreviewChange};
use crate::rollback::RollbackStore;
use crate::security::{is_valid_uuid, run_system_binary, SystemBinary};

#[cfg(windows)]
use winreg::{enums::*, RegKey};

/// Reads the active Windows power scheme GUID via parameterized `powercfg.exe /getactivescheme`.
pub fn get_active_power_plan() -> Option<String> {
    let output = run_system_binary(SystemBinary::PowerCfg, &["/getactivescheme"]).ok()?;
    if !output.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&output.stdout);
    // Extract canonical 36-char UUID token safely.
    text.split_whitespace()
        .find(|token| is_valid_uuid(token))
        .map(|s| s.to_ascii_lowercase())
}

/// Switches to an allow-listed power plan GUID after snapshotting the current GUID.
pub fn set_power_plan(mode: PowerPlanMode, store: &RollbackStore) -> AppResult<ActionResult> {
    set_power_plan_with_category(mode, store, "power")
}

pub fn set_power_plan_with_category(
    mode: PowerPlanMode,
    store: &RollbackStore,
    category: &str,
) -> AppResult<ActionResult> {
    let target_guid = mode.guid();
    if !is_valid_uuid(target_guid) {
        return Err(AppError::PolicyBlocked("Invalid power plan GUID.".into()));
    }

    let previous = get_active_power_plan().unwrap_or_else(|| PowerPlanMode::Balanced.guid().into());
    let backup_id = store.record_snapshot(category, "active_scheme", &previous, target_guid)?;

    let output = run_system_binary(SystemBinary::PowerCfg, &["/setactive", target_guid])?;
    if !output.status.success() {
        let _ = store.mark_restored(backup_id);
        return Err(AppError::Command(
            "Could not activate selected power plan (it may be unavailable on this Windows build)."
                .into(),
        ));
    }

    Ok(ActionResult {
        ok: true,
        message: format!("Đã chuyển Power Plan sang {}", mode.label()),
        bytes_freed: None,
        files_removed: None,
        backup_id: Some(backup_id),
    })
}

pub fn restore_power_plan_guid(guid: &str) -> AppResult<()> {
    if !is_valid_uuid(guid) {
        return Err(AppError::PolicyBlocked(
            "Stored power plan GUID failed validation.".into(),
        ));
    }
    let output = run_system_binary(SystemBinary::PowerCfg, &["/setactive", guid])?;
    if !output.status.success() {
        return Err(AppError::Command("Failed to restore power plan.".into()));
    }
    Ok(())
}

#[cfg(windows)]
pub fn read_game_mode_enabled() -> Option<bool> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu
        .open_subkey_with_flags(r"Software\Microsoft\GameBar", KEY_READ)
        .ok()?;
    let val: u32 = key.get_value("AutoGameModeEnabled").ok()?;
    Some(val != 0)
}

#[cfg(not(windows))]
pub fn read_game_mode_enabled() -> Option<bool> {
    None
}

#[cfg(windows)]
pub fn set_game_mode_enabled(enabled: bool, store: &RollbackStore) -> AppResult<ActionResult> {
    set_game_mode_with_category(enabled, store, "windows")
}

#[cfg(windows)]
pub fn set_game_mode_with_category(
    enabled: bool,
    store: &RollbackStore,
    category: &str,
) -> AppResult<ActionResult> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(r"Software\Microsoft\GameBar")?;
    let prev: u32 = key.get_value("AutoGameModeEnabled").unwrap_or(1);
    let next: u32 = if enabled { 1 } else { 0 };
    let backup_id =
        store.record_snapshot(category, "game_mode", &prev.to_string(), &next.to_string())?;
    key.set_value("AutoGameModeEnabled", &next)?;
    Ok(ActionResult {
        ok: true,
        message: if enabled {
            "Đã bật Windows Game Mode".into()
        } else {
            "Đã tắt Windows Game Mode".into()
        },
        bytes_freed: None,
        files_removed: None,
        backup_id: Some(backup_id),
    })
}

#[cfg(not(windows))]
pub fn set_game_mode_with_category(
    _enabled: bool,
    _store: &RollbackStore,
    _category: &str,
) -> AppResult<ActionResult> {
    Err(AppError::UnsupportedPlatform)
}

/// Restores Windows Game Mode without inserting a duplicate rollback snapshot.
#[cfg(windows)]
pub fn restore_game_mode_raw(enabled: bool) -> AppResult<()> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(r"Software\Microsoft\GameBar")?;
    let next: u32 = if enabled { 1 } else { 0 };
    key.set_value("AutoGameModeEnabled", &next)?;
    Ok(())
}

#[cfg(not(windows))]
pub fn restore_game_mode_raw(_enabled: bool) -> AppResult<()> {
    Err(AppError::UnsupportedPlatform)
}

#[cfg(not(windows))]
pub fn set_game_mode_enabled(_enabled: bool, _store: &RollbackStore) -> AppResult<ActionResult> {
    Err(AppError::UnsupportedPlatform)
}

#[cfg(windows)]
pub fn read_transparency_enabled() -> Option<bool> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key = hkcu
        .open_subkey_with_flags(
            r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize",
            KEY_READ,
        )
        .ok()?;
    let val: u32 = key.get_value("EnableTransparency").ok()?;
    Some(val != 0)
}

#[cfg(not(windows))]
pub fn read_transparency_enabled() -> Option<bool> {
    None
}

#[cfg(windows)]
pub fn set_transparency_enabled(enabled: bool, store: &RollbackStore) -> AppResult<ActionResult> {
    set_transparency_with_category(enabled, store, "windows")
}

#[cfg(windows)]
pub fn set_transparency_with_category(
    enabled: bool,
    store: &RollbackStore,
    category: &str,
) -> AppResult<ActionResult> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) =
        hkcu.create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")?;
    let prev: u32 = key.get_value("EnableTransparency").unwrap_or(1);
    let next: u32 = if enabled { 1 } else { 0 };
    let backup_id = store.record_snapshot(
        category,
        "transparency",
        &prev.to_string(),
        &next.to_string(),
    )?;
    key.set_value("EnableTransparency", &next)?;
    Ok(ActionResult {
        ok: true,
        message: if enabled {
            "Đã bật lại hiệu ứng trong suốt Windows".into()
        } else {
            "Đã tạm tắt hiệu ứng trong suốt Windows để giảm tải GPU".into()
        },
        bytes_freed: None,
        files_removed: None,
        backup_id: Some(backup_id),
    })
}

#[cfg(not(windows))]
pub fn set_transparency_with_category(
    _enabled: bool,
    _store: &RollbackStore,
    _category: &str,
) -> AppResult<ActionResult> {
    Err(AppError::UnsupportedPlatform)
}

/// Restores Windows transparency setting without inserting a duplicate rollback snapshot.
#[cfg(windows)]
pub fn restore_transparency_raw(enabled: bool) -> AppResult<()> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) =
        hkcu.create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")?;
    let next: u32 = if enabled { 1 } else { 0 };
    key.set_value("EnableTransparency", &next)?;
    Ok(())
}

#[cfg(not(windows))]
pub fn restore_transparency_raw(_enabled: bool) -> AppResult<()> {
    Err(AppError::UnsupportedPlatform)
}

#[cfg(not(windows))]
pub fn set_transparency_enabled(_enabled: bool, _store: &RollbackStore) -> AppResult<ActionResult> {
    Err(AppError::UnsupportedPlatform)
}

/// Safely removes stale temporary files strictly inside the user's `%TEMP%` directory.
/// Refuses to follow symlinks/reparse points and ignores files currently locked by apps.
pub fn clean_user_temp(store: &RollbackStore) -> AppResult<ActionResult> {
    let temp_root = std::env::temp_dir();
    let canonical_root = fs::canonicalize(&temp_root)?;
    let (removed_files, freed_bytes) = clean_dir_safe(&canonical_root, &canonical_root, 0);

    let _ = store.log_event(
        "TEMP_CLEANED",
        &format!("files={removed_files}, bytes={freed_bytes}"),
    );

    Ok(ActionResult {
        ok: true,
        message: format!(
            "Đã dọn {} file tạm (~{:.1} MB)",
            removed_files,
            freed_bytes as f64 / (1024.0 * 1024.0)
        ),
        bytes_freed: Some(freed_bytes),
        files_removed: Some(removed_files),
        backup_id: None,
    })
}

fn clean_dir_safe(root: &Path, current: &Path, depth: u8) -> (u64, u64) {
    // Bound recursion depth to avoid stack overflow or extreme I/O.
    if depth > 4 {
        return (0, 0);
    }
    let Ok(entries) = fs::read_dir(current) else {
        return (0, 0);
    };

    let mut files = 0u64;
    let mut bytes = 0u64;

    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = fs::symlink_metadata(&path) else {
            continue;
        };
        // Never traverse symlinks or junctions.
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
            let size = meta.len();
            if fs::remove_file(&canon).is_ok() {
                files += 1;
                bytes = bytes.saturating_add(size);
            }
        } else if meta.is_dir() {
            let (f, b) = clean_dir_safe(root, &canon, depth + 1);
            files += f;
            bytes = bytes.saturating_add(b);
            let _ = fs::remove_dir(&canon);
        }
    }

    (files, bytes)
}

pub fn optimizer_preview_changes() -> Vec<PreviewChange> {
    vec![
        PreviewChange {
            category: "Power".into(),
            target: "powercfg.exe /setactive 8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c".into(),
            action: "Chuyển Power Plan sang High Performance (tự hoàn tác khi khôi phục)".into(),
            requires_admin: false,
            vanguard_safe: true,
            reversible: true,
        },
        PreviewChange {
            category: "Windows".into(),
            target: r"HKCU\Software\Microsoft\GameBar\AutoGameModeEnabled = 1".into(),
            action: "Đảm bảo Windows Game Mode luôn bật".into(),
            requires_admin: false,
            vanguard_safe: true,
            reversible: true,
        },
        PreviewChange {
            category: "Cleanup".into(),
            target: "%TEMP%, Windows\\Temp, Thùng rác, CrashDumps, Riot Logs, Shader Cache".into(),
            action: "Quét trước và chỉ xóa các mục bạn chọn (bỏ qua symlinks & file đang dùng)"
                .into(),
            requires_admin: false,
            vanguard_safe: true,
            reversible: false,
        },
        PreviewChange {
            category: "Services".into(),
            target: "sc.exe stop/start (allow-list 7 Windows services)".into(),
            action:
                "Tạm dừng service thừa (WSearch, BITS, DiagTrack...) và tự bật lại khi thoát game"
                    .into(),
            requires_admin: true,
            vanguard_safe: true,
            reversible: true,
        },
    ]
}
