//! Puts back what ZapBoost changed, one recorded entry at a time.

use crate::error::{AppError, AppResult};
use crate::models::RollbackEntry;
use crate::{graphics, network, optimizer, services};

/// Restores the original value of `entry`. The caller marks the entry as restored.
pub fn restore_entry(entry: &RollbackEntry) -> AppResult<()> {
    let (key, previous) = (entry.tweak_key.as_str(), entry.previous_value.as_str());
    match (entry.category.as_str(), key) {
        ("power" | "auto_power", _) => optimizer::restore_power_plan_guid(previous),
        ("windows" | "auto_windows", "game_mode") => {
            optimizer::restore_game_mode_raw(stored_switch(previous)?)
        }
        ("windows" | "auto_windows", "transparency") => {
            optimizer::restore_transparency_raw(stored_switch(previous)?)
        }
        ("network_dns", _) => network::restore_adapter_dns(key, previous),
        ("network_qos", _) => network::remove_game_qos_policy_raw(),
        ("network_qos_scope", _) => network::restore_qos_scope_raw(previous),
        ("network_throttling", _) => network::restore_network_throttling_raw(previous),
        ("network_tcp", _) => network::restore_tcp_interface_raw(key, previous),
        ("service" | "auto_service", _) => services::restore_safe_service_raw(key, previous),
        ("graphics_gpu", _) => graphics::restore_gpu_preference_raw(key, previous),
        ("graphics_config", _) => graphics::restore_config(key, previous),
        _ => Err(AppError::InvalidInput(
            "Không nhận ra bản ghi hoàn tác này.".into(),
        )),
    }
}

/// On/off settings are stored as the number Windows keeps for them.
fn stored_switch(value: &str) -> AppResult<bool> {
    value
        .parse::<u32>()
        .map(|number| number != 0)
        .map_err(|_| AppError::InvalidInput("Giá trị gốc đã lưu không hợp lệ.".into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_entries_it_does_not_understand() {
        let entry = |category: &str, key: &str, previous: &str| RollbackEntry {
            id: 1,
            category: category.into(),
            tweak_key: key.into(),
            previous_value: previous.into(),
            applied_value: String::new(),
            created_at_unix: 0,
            active: true,
        };
        for (category, key, previous) in [
            ("unknown", "x", "1"),
            ("windows", "wallpaper", "1"),
            ("windows", "game_mode", "on"),
            ("power", "active_scheme", "not a plan"),
            ("service", "WinDefend", "running"),
            (
                "graphics_config",
                "valorant:../0",
                r"C:\x\GameUserSettings.ini",
            ),
            ("graphics_config", "valorant:0", r"C:\Windows\win.ini"),
        ] {
            let result = restore_entry(&entry(category, key, previous));
            assert!(result.is_err(), "{category}:{key}={previous}");
        }
    }
}
