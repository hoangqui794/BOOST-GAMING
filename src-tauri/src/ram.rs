use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::detector::ProcessMonitor;
use crate::error::AppResult;
use crate::models::{MemoryBreakdown, RamCleanResult};
use crate::rollback::RollbackStore;

fn pages_to_mb(pages: usize, page_size: usize) -> u64 {
    (pages as u64).saturating_mul(page_size as u64) / (1024 * 1024)
}

fn calc_percent(used: u64, total: u64) -> f32 {
    if total == 0 {
        return 0.0;
    }
    let pct = (used as f64 / total as f64) * 100.0;
    ((pct.clamp(0.0, 100.0)) * 10.0).round() as f32 / 10.0
}

#[cfg(windows)]
#[allow(unsafe_code)]
pub fn read_memory_breakdown() -> MemoryBreakdown {
    use windows_sys::Win32::System::ProcessStatus::{
        K32GetPerformanceInfo, PERFORMANCE_INFORMATION,
    };

    let mut info = PERFORMANCE_INFORMATION {
        cb: std::mem::size_of::<PERFORMANCE_INFORMATION>() as u32,
        CommitTotal: 0,
        CommitLimit: 0,
        CommitPeak: 0,
        PhysicalTotal: 0,
        PhysicalAvailable: 0,
        SystemCache: 0,
        KernelTotal: 0,
        KernelPaged: 0,
        KernelNonpaged: 0,
        PageSize: 0,
        HandleCount: 0,
        ProcessCount: 0,
        ThreadCount: 0,
    };

    // SAFETY: `info` is completely initialized with `cb` equal to its exact struct size.
    // Read-only kernel performance counters; requires zero elevation or process handles.
    let ok = unsafe { K32GetPerformanceInfo(&mut info, info.cb) != 0 };
    if !ok {
        return MemoryBreakdown::default();
    }

    let page_size = info.PageSize;
    let physical_total_mb = pages_to_mb(info.PhysicalTotal, page_size);
    let physical_available_mb = pages_to_mb(info.PhysicalAvailable, page_size);
    let physical_used_mb = physical_total_mb.saturating_sub(physical_available_mb);

    let commit_total_mb = pages_to_mb(info.CommitTotal, page_size);
    let commit_limit_mb = pages_to_mb(info.CommitLimit, page_size);
    let commit_available_mb = commit_limit_mb.saturating_sub(commit_total_mb);

    let standby_cache_mb = pages_to_mb(info.SystemCache, page_size);

    MemoryBreakdown {
        physical_total_mb,
        physical_used_mb,
        physical_available_mb,
        physical_usage_percent: calc_percent(physical_used_mb, physical_total_mb),
        commit_total_mb,
        commit_limit_mb,
        commit_available_mb,
        commit_usage_percent: calc_percent(commit_total_mb, commit_limit_mb),
        standby_cache_mb,
    }
}

#[cfg(not(windows))]
pub fn read_memory_breakdown() -> MemoryBreakdown {
    MemoryBreakdown::default()
}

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
    use super::*;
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

    #[test]
    fn converts_pages_and_clamps_percentages_safely() {
        assert_eq!(pages_to_mb(256, 4096), 1);
        assert_eq!(pages_to_mb(0, 4096), 0);
        assert_eq!(calc_percent(0, 0), 0.0);
        assert_eq!(calc_percent(500, 1000), 50.0);
        assert_eq!(calc_percent(1500, 1000), 100.0);
    }
}
