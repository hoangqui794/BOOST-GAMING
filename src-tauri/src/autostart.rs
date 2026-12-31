#[cfg(windows)]
use winreg::{enums::*, RegKey};

use crate::error::{AppError, AppResult};

/// Given to the copy Windows starts at sign-in, which stays in the tray.
pub const MINIMIZED_ARG: &str = "--minimized";
#[cfg(windows)]
const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
#[cfg(windows)]
const VALUE_NAME: &str = "RiotBoost";

pub fn started_minimized() -> bool {
    std::env::args().skip(1).any(|arg| arg == MINIMIZED_ARG)
}

fn command_for(exe: &std::path::Path) -> String {
    format!("\"{}\" {MINIMIZED_ARG}", exe.display())
}

/// True only when the entry starts this very copy of the app.
#[cfg(windows)]
pub fn is_enabled() -> bool {
    let Ok(exe) = std::env::current_exe() else {
        return false;
    };
    RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(RUN_KEY, KEY_READ)
        .and_then(|key| key.get_value::<String, _>(VALUE_NAME))
        .is_ok_and(|command| command.eq_ignore_ascii_case(&command_for(&exe)))
}

#[cfg(windows)]
pub fn set_enabled(enabled: bool) -> AppResult<()> {
    let (key, _) = RegKey::predef(HKEY_CURRENT_USER).create_subkey(RUN_KEY)?;
    if enabled {
        key.set_value(VALUE_NAME, &command_for(&std::env::current_exe()?))?;
    } else if let Err(err) = key.delete_value(VALUE_NAME) {
        if err.kind() != std::io::ErrorKind::NotFound {
            return Err(AppError::Io(err.kind().to_string()));
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn is_enabled() -> bool {
    false
}

#[cfg(not(windows))]
pub fn set_enabled(_enabled: bool) -> AppResult<()> {
    Err(AppError::UnsupportedPlatform)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_the_program_path() {
        assert_eq!(
            command_for(std::path::Path::new(
                r"C:\Program Files\RiotBoost\riotboost.exe"
            )),
            r#""C:\Program Files\RiotBoost\riotboost.exe" --minimized"#
        );
    }
}
