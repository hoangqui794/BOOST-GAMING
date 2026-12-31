use std::time::{Duration, Instant};

use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

use crate::error::{AppError, AppResult};

/// Tells an elevated copy which process it replaces, e.g. `--replaces-pid=1234`.
const REPLACES_ARG: &str = "--replaces-pid=";
const EXIT_WAIT: Duration = Duration::from_secs(10);

/// Asks Windows (UAC prompt) to start this same executable as Administrator.
/// Blocks until the user answers. The caller must exit once this returns `Ok`.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn start_elevated_copy() -> AppResult<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    const SE_ERR_ACCESSDENIED: usize = 5;

    let exe: Vec<u16> = std::env::current_exe()?
        .as_os_str()
        .encode_wide()
        .chain(Some(0))
        .collect();
    let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain(Some(0)).collect() };
    let verb = wide("runas");
    let args = wide(&format!("{REPLACES_ARG}{}", std::process::id()));

    // SAFETY: every pointer is either null or a NUL-terminated UTF-16 buffer that outlives the
    // call. Nothing comes from the frontend: the path is our own and the argument is our PID.
    let code = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            exe.as_ptr(),
            args.as_ptr(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    } as usize;

    match code {
        33.. => Ok(()),
        SE_ERR_ACCESSDENIED => Err(AppError::ElevationDeclined),
        _ => Err(AppError::Command(format!("ShellExecute {code}"))),
    }
}

#[cfg(not(windows))]
pub fn start_elevated_copy() -> AppResult<()> {
    Err(AppError::UnsupportedPlatform)
}

fn parse_replaced_pid(args: impl Iterator<Item = String>) -> Option<u32> {
    args.filter_map(|arg| arg.strip_prefix(REPLACES_ARG)?.parse().ok())
        .next()
}

/// Must run before anything else at startup. Lets the previous copy release the single-instance
/// lock and its WebView2 data folder; otherwise this copy would only refocus the old window.
pub fn wait_for_replaced_instance() {
    if let Some(pid) = parse_replaced_pid(std::env::args().skip(1)) {
        wait_for_exit(pid, EXIT_WAIT);
    }
}

/// Waits until `pid` and its direct children are gone. Returns `false` on timeout.
fn wait_for_exit(pid: u32, timeout: Duration) -> bool {
    let pid = Pid::from_u32(pid);
    let deadline = Instant::now() + timeout;
    let mut sys = System::new();
    loop {
        sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing(),
        );
        let alive = sys
            .processes()
            .iter()
            .any(|(id, process)| *id == pid || process.parent() == Some(pid));
        if !alive {
            return true;
        }
        if Instant::now() >= deadline {
            return false;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_only_a_numeric_replaced_pid() {
        let parse = |args: &[&str]| parse_replaced_pid(args.iter().map(|a| a.to_string()));
        assert_eq!(parse(&["--replaces-pid=1234"]), Some(1234));
        assert_eq!(parse(&["other", "--replaces-pid=7"]), Some(7));
        assert_eq!(parse(&[]), None);
        assert_eq!(parse(&["--replaces-pid="]), None);
        assert_eq!(parse(&["--replaces-pid=12 & calc"]), None);
    }

    #[cfg(windows)]
    #[test]
    fn waits_for_a_process_to_exit() {
        let mut child = std::process::Command::new(r"C:\Windows\System32\PING.EXE")
            .args(["-n", "3", "127.0.0.1"])
            .stdout(std::process::Stdio::null())
            .spawn()
            .expect("ping starts");
        let pid = child.id();
        assert!(!wait_for_exit(pid, Duration::from_millis(200)));
        let reaper = std::thread::spawn(move || child.wait());
        assert!(wait_for_exit(pid, Duration::from_secs(15)));
        let _ = reaper.join();
    }
}
