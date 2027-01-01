use crate::error::{AppError, AppResult};
use crate::models::{ActionResult, SafeServiceId, SafeServiceInfo};
use crate::rollback::RollbackStore;
use crate::security::{is_elevated, run_system_binary, SystemBinary};

/// Language-independent parser for `sc.exe query <service>` output.
/// Reads the numeric Win32 state code on the `STATE` line (1=Stopped, 4=Running, 2/3/5/6=Pending).
pub fn parse_sc_state(stdout: &str) -> &'static str {
    for line in stdout.lines() {
        let trimmed = line.trim();
        let Some((_, rhs)) = trimmed.split_once(':') else {
            continue;
        };
        let mut tokens = rhs.split_whitespace();
        let Some(first) = tokens.next() else {
            continue;
        };
        if matches!(first, "1" | "2" | "3" | "4" | "5" | "6" | "7") {
            return match first {
                "1" | "7" => "stopped",
                "4" => "running",
                "2" | "3" | "5" | "6" => "pending",
                _ => "unknown",
            };
        }
    }
    "unknown"
}

pub fn query_service_status(id: SafeServiceId) -> String {
    let Ok(output) = run_system_binary(SystemBinary::Sc, &["query", id.service_name()]) else {
        return "unknown".into();
    };
    if output.status.code() == Some(1060) {
        return "not_installed".into();
    }
    if !output.status.success() {
        return "unknown".into();
    }
    let text = String::from_utf8_lossy(&output.stdout);
    parse_sc_state(&text).into()
}

pub fn list_safe_services() -> Vec<SafeServiceInfo> {
    SafeServiceId::all()
        .iter()
        .map(|id| SafeServiceInfo {
            id: *id,
            service_name: id.service_name().to_string(),
            display_name: id.display_name().to_string(),
            description: id.description().to_string(),
            status: query_service_status(*id),
            auto_pause_recommended: id.auto_pause_recommended(),
        })
        .collect()
}

/// Stops or starts an allow-listed Windows service with rollback snapshot support.
/// Requires Administrator privileges; impossible to control `vgc` or core Windows services.
pub fn set_safe_service_running(
    id: SafeServiceId,
    running: bool,
    store: &RollbackStore,
    category: &str,
) -> AppResult<ActionResult> {
    if !is_elevated() {
        return Err(AppError::ElevationRequired);
    }

    let current = query_service_status(id);
    if current == "not_installed" {
        return Ok(ActionResult {
            ok: true,
            message: format!("Service {} không tồn tại trên máy này.", id.service_name()),
            bytes_freed: None,
            files_removed: None,
            backup_id: None,
        });
    }

    if !running && current == "stopped" {
        return Ok(ActionResult {
            ok: true,
            message: format!("{} hiện đã dừng sẵn.", id.display_name()),
            bytes_freed: None,
            files_removed: None,
            backup_id: None,
        });
    }

    if running && current == "running" {
        return Ok(ActionResult {
            ok: true,
            message: format!("{} hiện đang chạy.", id.display_name()),
            bytes_freed: None,
            files_removed: None,
            backup_id: None,
        });
    }

    if !running {
        let snapshot = store.record_snapshot(category, id.service_name(), "running", "stopped")?;
        let out = run_system_binary(SystemBinary::Sc, &["stop", id.service_name()])?;
        if !out.status.success() {
            let _ = store.cancel_snapshot(&snapshot);
            return Err(AppError::Command(format!(
                "Không thể tạm dừng service {} (mã lỗi {:?}).",
                id.service_name(),
                out.status.code()
            )));
        }
        Ok(ActionResult {
            ok: true,
            message: format!(
                "Đã tạm dừng {} (có thể khôi phục 1 chạm).",
                id.display_name()
            ),
            bytes_freed: None,
            files_removed: None,
            backup_id: Some(snapshot.id),
        })
    } else {
        let out = run_system_binary(SystemBinary::Sc, &["start", id.service_name()])?;
        if !out.status.success() && out.status.code() != Some(1056) {
            return Err(AppError::Command(format!(
                "Không thể bật lại service {} (mã lỗi {:?}).",
                id.service_name(),
                out.status.code()
            )));
        }
        let _ = store.log_event("SERVICE_STARTED", id.service_name());
        let _ = store.close_if_original(category, id.service_name(), "running");
        Ok(ActionResult {
            ok: true,
            message: format!("Đã bật lại {}.", id.display_name()),
            bytes_freed: None,
            files_removed: None,
            backup_id: None,
        })
    }
}

/// Restores an allow-listed service state without creating a duplicate snapshot.
/// Validates `service_name` strictly through `SafeServiceId::from_service_name`
/// so even a tampered SQLite database cannot touch protected services.
pub fn restore_safe_service_raw(service_name: &str, prev_state: &str) -> AppResult<()> {
    let Some(id) = SafeServiceId::from_service_name(service_name) else {
        return Err(AppError::PolicyBlocked(
            "Service name is not in the immutable allow-list.".into(),
        ));
    };
    if !is_elevated() {
        return Err(AppError::ElevationRequired);
    }
    if prev_state == "running" {
        let out = run_system_binary(SystemBinary::Sc, &["start", id.service_name()])?;
        // 1056 = ERROR_SERVICE_ALREADY_RUNNING
        if !out.status.success() && out.status.code() != Some(1056) {
            return Err(AppError::Command(format!(
                "Failed to restart service {}",
                id.service_name()
            )));
        }
    }
    Ok(())
}

/// Temporarily pauses recommended background services when entering a Riot game.
/// No-op when running without Administrator privileges.
pub fn auto_pause_recommended_services(store: &RollbackStore) -> usize {
    if !is_elevated() {
        return 0;
    }
    let mut paused = 0usize;
    for id in SafeServiceId::all() {
        if !id.auto_pause_recommended() {
            continue;
        }
        if query_service_status(*id) == "running"
            && set_safe_service_running(*id, false, store, "auto_service").is_ok()
        {
            paused += 1;
        }
    }
    paused
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_sc_query_numeric_states_language_independently() {
        let running = "SERVICE_NAME: WSearch\r\n        TYPE               : 10  WIN32_OWN_PROCESS\r\n        STATE              : 4  RUNNING\r\n";
        let stopped = "SERVICE_NAME: Spooler\r\n        ETAT               : 1  ARRETE\r\n";
        let pending = "SERVICE_NAME: BITS\r\n        STATE              : 3  STOP_PENDING\r\n";
        assert_eq!(parse_sc_state(running), "running");
        assert_eq!(parse_sc_state(stopped), "stopped");
        assert_eq!(parse_sc_state(pending), "pending");
        assert_eq!(parse_sc_state("invalid"), "unknown");
    }

    #[test]
    fn allow_list_accepts_only_safe_services_and_blocks_vanguard() {
        assert_eq!(
            SafeServiceId::from_service_name("WSearch"),
            Some(SafeServiceId::WSearch)
        );
        assert_eq!(
            SafeServiceId::from_service_name("bits"),
            Some(SafeServiceId::Bits)
        );
        assert_eq!(
            SafeServiceId::from_service_name("DiagTrack"),
            Some(SafeServiceId::DiagTrack)
        );
        assert_eq!(SafeServiceId::from_service_name("vgc"), None);
        assert_eq!(SafeServiceId::from_service_name("WinDefend"), None);
        assert_eq!(SafeServiceId::from_service_name("Dhcp"), None);
        assert_eq!(SafeServiceId::from_service_name("RpcSs"), None);
    }
}
