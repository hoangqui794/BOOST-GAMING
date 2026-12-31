use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::detector::ProcessMonitor;
use crate::error::AppResult;
use crate::models::RamCleanResult;
use crate::rollback::RollbackStore;

#[cfg(windows)]
#[allow(unsafe_code)]
fn trim_single_pid(pid: u32) -> bool {
    use windows_sys::Win32::Foundation::{CloseHandle, HANDLE};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, SetProcessWorkingSetSize, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SET_QUOTA,
    };

    // SAFETY: Caller (`trim_working_sets`) obtains PIDs strictly from `ProcessMonitor::list_trimmable_pids`,
    // which filters out self PID and every protected Riot/Vanguard/Windows process.
    // The handle is validated non-null and always closed before returning.
    unsafe {
        let handle: HANDLE = OpenProcess(
            PROCESS_SET_QUOTA | PROCESS_QUERY_LIMITED_INFORMATION,
            0,
            pid,
        );
        if handle.is_null() {
            return false;
        }
        let ok = SetProcessWorkingSetSize(handle, usize::MAX, usize::MAX) != 0;
        CloseHandle(handle);
        ok
    }
}

#[cfg(windows)]
pub fn trim_working_sets(
    monitor: &ProcessMonitor,
    store: &RollbackStore,
    reason: &str,
) -> AppResult<RamCleanResult> {
    let (before_used_mb, _, _) = monitor.memory_usage_snapshot()?;
    let pids = monitor.list_trimmable_pids(30)?;

    let mut trimmed = 0usize;
    for pid in pids {
        if trim_single_pid(pid) {
            trimmed += 1;
        }
    }

    // Give Windows memory manager a brief moment to reclaim pages into standby/free counters.
    std::thread::sleep(Duration::from_millis(150));

    let (after_used_mb, _, _) = monitor.memory_usage_snapshot()?;
    let freed_mb = (before_used_mb as i64 - after_used_mb as i64).max(0);
    let timestamp_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);

    let _ = store.log_event(
        "RAM_TRIMMED",
        &format!(
            "reason={reason}, trimmed={trimmed}, before_mb={before_used_mb}, after_mb={after_used_mb}, freed_mb={freed_mb}"
        ),
    );

    Ok(RamCleanResult {
        freed_mb,
        before_used_mb,
        after_used_mb,
        trimmed_processes: trimmed,
        timestamp_unix,
    })
}

#[cfg(not(windows))]
pub fn trim_working_sets(
    _monitor: &ProcessMonitor,
    _store: &RollbackStore,
    _reason: &str,
) -> AppResult<RamCleanResult> {
    Err(crate::error::AppError::UnsupportedPlatform)
}

#[cfg(test)]
mod tests {
    use crate::whitelist::is_protected_process;

    #[test]
    fn vanguard_and_system_processes_are_never_eligible_for_trim() {
        assert!(is_protected_process("vgc.exe"));
        assert!(is_protected_process("VALORANT-Win64-Shipping.exe"));
        assert!(is_protected_process("League of Legends.exe"));
        assert!(is_protected_process("Memory Compression"));
        assert!(is_protected_process("Secure System"));
        assert!(is_protected_process("csrss.exe"));
        assert!(is_protected_process("riotboost.exe"));
        assert!(!is_protected_process("chrome-headless-shell.exe"));
    }
}
