use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Output};

use crate::error::{AppError, AppResult};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Strict allow-list of System32 binaries that Rust is allowed to execute.
/// Arbitrary executable paths or shell interpreters (`cmd.exe`) are forbidden.
#[derive(Debug, Clone, Copy)]
pub enum SystemBinary {
    PowerCfg,
    IpConfig,
    NetSh,
    Sc,
    PowerShellReadOnly,
    /// Ends a background app the player chose to close.
    TaskKill,
    /// Read-only sensor queries; installed by the NVIDIA driver, absent on other GPUs.
    NvidiaSmi,
}

impl SystemBinary {
    #[cfg(windows)]
    fn path(self) -> PathBuf {
        let sys_root = std::env::var_os("SystemRoot")
            .map(PathBuf::from)
            .unwrap_or_else(|| PathBuf::from(r"C:\Windows"));
        let rel = match self {
            Self::PowerCfg => r"System32\powercfg.exe",
            Self::IpConfig => r"System32\ipconfig.exe",
            Self::NetSh => r"System32\netsh.exe",
            Self::Sc => r"System32\sc.exe",
            Self::PowerShellReadOnly => r"System32\WindowsPowerShell\v1.0\powershell.exe",
            Self::TaskKill => r"System32\taskkill.exe",
            Self::NvidiaSmi => r"System32\nvidia-smi.exe",
        };
        sys_root.join(rel)
    }
}

/// Runs an allow-listed System32 executable with parameterized args (zero shell interpolation).
#[cfg(windows)]
pub fn run_system_binary(bin: SystemBinary, args: &[&str]) -> AppResult<Output> {
    let exe_path = bin.path();
    if !exe_path.is_file() {
        return Err(AppError::Command(format!(
            "Expected system binary missing: {}",
            exe_path.display()
        )));
    }
    let mut cmd = Command::new(&exe_path);
    cmd.args(args);
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.output()
        .map_err(|e| AppError::Command(format!("Failed to execute binary: {}", e.kind())))
}

#[cfg(not(windows))]
pub fn run_system_binary(_bin: SystemBinary, _args: &[&str]) -> AppResult<Output> {
    Err(AppError::UnsupportedPlatform)
}

/// Strictly validates canonical lowercase UUID format (`8-4-4-4-12` hex).
pub fn is_valid_uuid(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 36 {
        return false;
    }
    for (idx, b) in bytes.iter().enumerate() {
        let should_hyphen = matches!(idx, 8 | 13 | 18 | 23);
        if should_hyphen {
            if *b != b'-' {
                return false;
            }
        } else if !b.is_ascii_hexdigit() {
            return false;
        }
    }
    true
}

/// Validates a network adapter name read from Windows against safe characters.
pub fn is_safe_adapter_name(name: &str) -> bool {
    let trimmed = name.trim();
    !trimmed.is_empty()
        && trimmed.len() <= 128
        && !trimmed.contains(['\r', '\n', '"', ';', '&', '|', '`', '$', '<', '>'])
}

/// Validates a process executable name before matching against running processes.
/// Blocks empty strings, path separators, traversal markers, and shell metacharacters.
pub fn is_safe_process_name(name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.len() > 128 || trimmed.contains("..") {
        return false;
    }
    trimmed
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-' | b'_' | b' '))
}

/// Verifies `candidate` resolves inside `allowed_root` and rejects parent traversal (`..`)
/// and symlink / reparse-point escapes.
pub fn ensure_contained_no_symlink(allowed_root: &Path, candidate: &Path) -> AppResult<PathBuf> {
    if candidate
        .components()
        .any(|c| matches!(c, Component::ParentDir))
    {
        return Err(AppError::PolicyBlocked(
            "Parent directory traversal ('..') is forbidden.".into(),
        ));
    }

    let meta = fs::symlink_metadata(candidate)?;
    if meta.file_type().is_symlink() {
        return Err(AppError::PolicyBlocked(
            "Symlinks are forbidden for security reasons.".into(),
        ));
    }

    let canonical_root = fs::canonicalize(allowed_root)?;
    let canonical_candidate = fs::canonicalize(candidate)?;

    if !canonical_candidate.starts_with(&canonical_root) {
        return Err(AppError::PolicyBlocked(
            "Path escapes the allowed base directory.".into(),
        ));
    }

    Ok(canonical_candidate)
}

/// Atomically writes `content` to `target` via a sibling temp file + flush + rename.
/// Prevents corrupting config files if power is lost or app is killed mid-write.
pub fn safe_atomic_write(target: &Path, content: &str) -> AppResult<()> {
    let parent = target
        .parent()
        .ok_or_else(|| AppError::InvalidInput("Target path has no parent directory.".into()))?;
    if !parent.is_dir() {
        return Err(AppError::InvalidInput(
            "Target parent directory does not exist.".into(),
        ));
    }
    let file_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| AppError::InvalidInput("Invalid target filename.".into()))?;
    let tmp_path = parent.join(format!(".{file_name}.zapboost.tmp"));

    let mut file = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .open(&tmp_path)?;
    file.write_all(content.as_bytes())?;
    file.sync_all()?;
    drop(file);

    // Replaces an existing file in one step, so the target is never missing.
    if let Err(err) = fs::rename(&tmp_path, target) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err.into());
    }
    Ok(())
}

/// Returns the app-owned local data folder: `%LOCALAPPDATA%\ZapBoost`.
pub fn app_data_dir() -> AppResult<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .ok_or_else(|| AppError::Io("LOCALAPPDATA environment variable missing".into()))?;

    #[cfg(not(windows))]
    let base = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join(".local/share"))
        .unwrap_or_else(|| PathBuf::from("."));

    let dir = base.join("ZapBoost");
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

#[cfg(windows)]
pub fn is_elevated() -> bool {
    use std::sync::OnceLock;
    static ELEVATED_CACHE: OnceLock<bool> = OnceLock::new();
    *ELEVATED_CACHE.get_or_init(|| {
        let output = run_system_binary(
            SystemBinary::PowerShellReadOnly,
            &[
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                "([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)",
            ],
        );
        matches!(
            output,
            Ok(o) if o.status.success() && String::from_utf8_lossy(&o.stdout).trim().eq_ignore_ascii_case("true")
        )
    })
}

#[cfg(not(windows))]
pub fn is_elevated() -> bool {
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replaces_an_existing_file_without_leftovers() {
        let dir = std::env::temp_dir().join(format!("zapboost-atomic-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("test dir");
        let target = dir.join("game.ini");
        safe_atomic_write(&target, "one").expect("create");
        safe_atomic_write(&target, "two").expect("replace");
        assert_eq!(fs::read_to_string(&target).expect("read"), "two");
        assert_eq!(fs::read_dir(&dir).expect("list").count(), 1);
        fs::remove_dir_all(&dir).expect("cleanup");
    }

    #[test]
    fn validates_uuids_strictly() {
        assert!(is_valid_uuid("8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c"));
        assert!(!is_valid_uuid(
            "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c & calc"
        ));
        assert!(!is_valid_uuid("../etc/passwd"));
        assert!(!is_valid_uuid(""));
    }

    #[test]
    fn rejects_dangerous_adapter_names() {
        assert!(is_safe_adapter_name("Ethernet"));
        assert!(is_safe_adapter_name("Wi-Fi"));
        assert!(!is_safe_adapter_name("Wi-Fi\"; calc.exe"));
        assert!(!is_safe_adapter_name("Eth\nInjected"));
        assert!(!is_safe_adapter_name(""));
    }

    #[test]
    fn blocks_parent_traversal() {
        let base = std::env::temp_dir();
        let bad = base.join("..").join("secret.txt");
        let err = ensure_contained_no_symlink(&base, &bad);
        assert!(err.is_err());
    }

    #[test]
    fn validates_process_names_strictly() {
        assert!(is_safe_process_name("chrome-headless-shell.exe"));
        assert!(is_safe_process_name("League of Legends.exe"));
        assert!(!is_safe_process_name(""));
        assert!(!is_safe_process_name(r"C:\Windows\cmd.exe"));
        assert!(!is_safe_process_name("../chrome.exe"));
        assert!(!is_safe_process_name("chrome.exe & calc"));
    }
}
