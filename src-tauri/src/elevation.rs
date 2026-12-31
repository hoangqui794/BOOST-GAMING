use std::time::{Duration, Instant};

use serde::{de::DeserializeOwned, Deserialize, Serialize};
use sysinfo::{Pid, ProcessRefreshKind, ProcessesToUpdate, System};

use crate::autostart;
use crate::error::{AppError, AppResult};
use crate::models::{DnsPreset, SafeServiceId};
use crate::rollback::RollbackStore;
use crate::security::is_elevated;

/// Tells an elevated copy which process it replaces, e.g. `--replaces-pid=1234`.
const REPLACES_ARG: &str = "--replaces-pid=";
/// What the elevated copy should finish, e.g. `--then=dns:cloudflare`.
const THEN_ARG: &str = "--then=";
const KEY_ALWAYS_ADMIN: &str = "always_admin";
const EXIT_WAIT: Duration = Duration::from_secs(10);

/// The closed set of actions that may be carried across a restart as Administrator.
/// Anything else on the command line is ignored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AdminAction {
    Dns {
        preset: DnsPreset,
    },
    Qos {
        enabled: bool,
    },
    LowLatency {
        enabled: bool,
    },
    Service {
        id: SafeServiceId,
        running: bool,
    },
    RestoreAll,
    /// Turn automatic DNS selection on and run it once.
    AutoDns,
}

/// The snake_case name serde gives a unit variant.
fn variant_name<T: Serialize>(value: T) -> String {
    serde_json::to_value(value)
        .ok()
        .and_then(|v| v.as_str().map(str::to_string))
        .unwrap_or_default()
}

fn parse_variant<T: DeserializeOwned>(name: &str) -> Option<T> {
    serde_json::from_value(serde_json::Value::String(name.into())).ok()
}

impl AdminAction {
    fn to_arg(self) -> String {
        let switch = |on: bool| if on { "on" } else { "off" };
        match self {
            Self::Dns { preset } => format!("dns:{}", variant_name(preset)),
            Self::Qos { enabled } => format!("qos:{}", switch(enabled)),
            Self::LowLatency { enabled } => format!("low_latency:{}", switch(enabled)),
            Self::Service { id, running } => {
                format!("service:{}:{}", variant_name(id), switch(running))
            }
            Self::RestoreAll => "restore_all".into(),
            Self::AutoDns => "auto_dns".into(),
        }
    }

    fn from_arg(arg: &str) -> Option<Self> {
        let switch = |raw: &str| match raw {
            "on" => Some(true),
            "off" => Some(false),
            _ => None,
        };
        let parts: Vec<&str> = arg.split(':').collect();
        match parts[..] {
            ["dns", preset] => parse_variant(preset).map(|preset| Self::Dns { preset }),
            ["qos", on] => switch(on).map(|enabled| Self::Qos { enabled }),
            ["low_latency", on] => switch(on).map(|enabled| Self::LowLatency { enabled }),
            ["service", id, on] => Some(Self::Service {
                id: parse_variant(id)?,
                running: switch(on)?,
            }),
            ["restore_all"] => Some(Self::RestoreAll),
            ["auto_dns"] => Some(Self::AutoDns),
            _ => None,
        }
    }
}

/// Asks Windows (UAC prompt) to start this same executable as Administrator.
/// Blocks until the user answers. The caller must exit once this returns `Ok`.
#[cfg(windows)]
#[allow(unsafe_code)]
pub fn start_elevated_copy(then: Option<AdminAction>, minimized: bool) -> AppResult<()> {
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
    let mut args = format!("{REPLACES_ARG}{}", std::process::id());
    if let Some(action) = then {
        args.push_str(&format!(" {THEN_ARG}{}", action.to_arg()));
    }
    if minimized {
        args.push(' ');
        args.push_str(autostart::MINIMIZED_ARG);
    }
    let args = wide(&args);

    // SAFETY: every pointer is either null or a NUL-terminated UTF-16 buffer that outlives the
    // call. The path is our own; the arguments are our PID and a value of the closed `AdminAction`
    // enum, so no frontend text reaches the command line.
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
pub fn start_elevated_copy(_then: Option<AdminAction>, _minimized: bool) -> AppResult<()> {
    Err(AppError::UnsupportedPlatform)
}

fn parse_replaced_pid(args: impl Iterator<Item = String>) -> Option<u32> {
    args.filter_map(|arg| arg.strip_prefix(REPLACES_ARG)?.parse().ok())
        .next()
}

fn parse_action(args: impl Iterator<Item = String>) -> Option<AdminAction> {
    args.filter_map(|arg| AdminAction::from_arg(arg.strip_prefix(THEN_ARG)?))
        .next()
}

/// The action to finish after a restart as Administrator, if this is such a restart.
pub fn startup_action() -> Option<AdminAction> {
    parse_action(std::env::args().skip(1))
}

pub fn always_admin(store: &RollbackStore) -> bool {
    matches!(store.get_setting(KEY_ALWAYS_ADMIN), Ok(Some(value)) if value == "true")
}

pub fn set_always_admin(store: &RollbackStore, enabled: bool) -> AppResult<()> {
    store.set_setting(KEY_ALWAYS_ADMIN, &enabled.to_string())
}

/// Honours "always open as Administrator". Returns `true` when an elevated copy took over and
/// this process must exit; a declined prompt simply continues without the extra rights.
pub fn elevate_at_start(store: &RollbackStore) -> bool {
    let is_replacement = parse_replaced_pid(std::env::args().skip(1)).is_some();
    if is_replacement || !always_admin(store) || another_copy_is_running() || is_elevated() {
        return false;
    }
    start_elevated_copy(None, autostart::started_minimized()).is_ok()
}

/// Opening the shortcut again should just show the running window, not prompt.
fn another_copy_is_running() -> bool {
    let Some(own_name) = std::env::current_exe()
        .ok()
        .and_then(|path| path.file_name().map(|name| name.to_ascii_lowercase()))
    else {
        return false;
    };
    let own_pid = Pid::from_u32(std::process::id());
    let mut sys = System::new();
    sys.refresh_processes_specifics(ProcessesToUpdate::All, true, ProcessRefreshKind::nothing());
    sys.processes()
        .iter()
        .any(|(pid, process)| *pid != own_pid && process.name().to_ascii_lowercase() == own_name)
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

    #[test]
    fn carries_only_known_actions_across_a_restart() {
        let mut actions = vec![
            AdminAction::Qos { enabled: true },
            AdminAction::LowLatency { enabled: false },
            AdminAction::RestoreAll,
            AdminAction::AutoDns,
        ];
        for preset in [
            DnsPreset::Dhcp,
            DnsPreset::Cloudflare,
            DnsPreset::Google,
            DnsPreset::Quad9,
            DnsPreset::OpenDns,
        ] {
            actions.push(AdminAction::Dns { preset });
        }
        for id in SafeServiceId::all() {
            actions.push(AdminAction::Service {
                id: *id,
                running: false,
            });
        }
        for action in actions {
            let arg = action.to_arg();
            assert!(arg
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b':')));
            assert_eq!(AdminAction::from_arg(&arg), Some(action), "{arg}");
        }

        let parse = |args: &[&str]| parse_action(args.iter().map(|a| a.to_string()));
        assert_eq!(
            parse(&["--replaces-pid=5", "--then=dns:cloudflare"]),
            Some(AdminAction::Dns {
                preset: DnsPreset::Cloudflare
            })
        );
        for bad in [
            "--then=dns:6.6.6.6",
            "--then=service:WinDefend:off",
            "--then=service:vgc:off",
            "--then=qos:1",
            "--then=",
            "dns:google",
        ] {
            assert_eq!(parse(&[bad]), None, "{bad}");
        }
    }

    #[test]
    fn remembers_the_always_admin_choice() {
        let store = RollbackStore::open_in_memory().expect("in-memory db");
        assert!(!always_admin(&store));
        set_always_admin(&store, true).expect("saved");
        assert!(always_admin(&store));
        set_always_admin(&store, false).expect("saved");
        assert!(!always_admin(&store));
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
