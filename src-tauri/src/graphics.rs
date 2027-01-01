use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::error::{AppError, AppResult};
use crate::models::{ActionResult, GameId, GpuInfo, GraphicsOverview, GraphicsPreset};
use crate::optimizer::{read_game_mode_enabled, read_transparency_enabled};
use crate::rollback::RollbackStore;
use crate::security::{app_data_dir, run_system_binary, safe_atomic_write, SystemBinary};

#[cfg(windows)]
use winreg::{enums::*, RegKey};

/// Reads Windows Hardware-Accelerated GPU Scheduling (HAGS) state (read-only).
/// Value 2 = Enabled, 1 = Disabled. Changing HAGS requires a reboot.
#[cfg(windows)]
pub fn read_hags_enabled() -> Option<bool> {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let key = hklm
        .open_subkey_with_flags(
            r"SYSTEM\CurrentControlSet\Control\GraphicsDrivers",
            KEY_READ,
        )
        .ok()?;
    let val: u32 = key.get_value("HwSchMode").ok()?;
    Some(val == 2)
}

#[cfg(not(windows))]
pub fn read_hags_enabled() -> Option<bool> {
    None
}

/// Static, zero-interpolation read-only CIM query to list GPU adapters & refresh rates.
pub fn detect_gpus() -> Vec<GpuInfo> {
    // The query takes about a second, while every action in the UI asks for this again.
    static CACHE: Mutex<Option<(Instant, Vec<GpuInfo>)>> = Mutex::new(None);
    let Ok(mut cache) = CACHE.lock() else {
        return query_gpus();
    };
    match &*cache {
        Some((at, gpus)) if at.elapsed() < GPU_CACHE_TTL && !gpus.is_empty() => gpus.clone(),
        _ => {
            let gpus = query_gpus();
            *cache = Some((Instant::now(), gpus.clone()));
            gpus
        }
    }
}

const GPU_CACHE_TTL: Duration = Duration::from_secs(60);

fn query_gpus() -> Vec<GpuInfo> {
    const STATIC_QUERY: &str = "Get-CimInstance Win32_VideoController | Select-Object Name,DriverVersion,CurrentRefreshRate,MaxRefreshRate,CurrentHorizontalResolution,CurrentVerticalResolution | ConvertTo-Json -Compress";
    let Ok(output) = run_system_binary(
        SystemBinary::PowerShellReadOnly,
        &["-NoProfile", "-NonInteractive", "-Command", STATIC_QUERY],
    ) else {
        return Vec::new();
    };
    if !output.status.success() {
        return Vec::new();
    }
    let raw = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if raw.is_empty() {
        return Vec::new();
    }

    let parsed: Result<serde_json::Value, _> = serde_json::from_str(&raw);
    let Ok(json) = parsed else {
        return Vec::new();
    };
    let list = match json {
        serde_json::Value::Array(arr) => arr,
        single @ serde_json::Value::Object(_) => vec![single],
        _ => Vec::new(),
    };

    let gpus: Vec<GpuInfo> = list
        .into_iter()
        .filter_map(|item| {
            let name = item.get("Name")?.as_str()?.trim().to_string();
            let driver_version = item
                .get("DriverVersion")
                .and_then(|v| v.as_str())
                .unwrap_or("Unknown")
                .to_string();
            let vendor = infer_gpu_vendor(&name).to_string();
            let refresh_rate_hz = item
                .get("CurrentRefreshRate")
                .and_then(|v| v.as_u64())
                .map(|v| v as u32);
            let max_refresh_rate_hz = item
                .get("MaxRefreshRate")
                .and_then(|v| v.as_u64())
                .map(|v| v as u32);
            let resolution = match (
                item.get("CurrentHorizontalResolution")
                    .and_then(|v| v.as_u64()),
                item.get("CurrentVerticalResolution")
                    .and_then(|v| v.as_u64()),
            ) {
                (Some(w), Some(h)) => Some(format!("{w}x{h}")),
                _ => None,
            };
            Some(GpuInfo {
                name,
                driver_version,
                vendor,
                refresh_rate_hz,
                max_refresh_rate_hz,
                resolution,
            })
        })
        .collect();
    let hz = gpus.iter().filter_map(|gpu| gpu.refresh_rate_hz).max();
    DISPLAY_HZ.store(hz.unwrap_or(0), Ordering::Relaxed);
    gpus
}

fn infer_gpu_vendor(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if lower.contains("nvidia")
        || lower.contains("geforce")
        || lower.contains("rtx")
        || lower.contains("gtx")
    {
        "NVIDIA"
    } else if lower.contains("amd") || lower.contains("radeon") {
        "AMD"
    } else if lower.contains("intel") || lower.contains("arc") || lower.contains("iris") {
        "Intel"
    } else {
        "Other"
    }
}

/// Reads installed Riot game directories from `%PROGRAMDATA%\Riot Games\RiotClientInstalls.json`.
fn read_riot_install_dirs() -> Vec<PathBuf> {
    let program_data = std::env::var_os("PROGRAMDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(r"C:\ProgramData"));
    let installs_path = program_data
        .join("Riot Games")
        .join("RiotClientInstalls.json");
    if !installs_path.is_file() || is_symlink(&installs_path) {
        return Vec::new();
    }
    let Ok(raw) = fs::read_to_string(&installs_path) else {
        return Vec::new();
    };
    let Ok(json) = serde_json::from_str::<serde_json::Value>(&raw) else {
        return Vec::new();
    };
    let Some(map) = json.get("associated_client").and_then(|v| v.as_object()) else {
        return Vec::new();
    };
    // Riot writes forward slashes, but Windows matches GPU preferences by exact path text.
    map.keys()
        .map(|dir| PathBuf::from(dir.replace('/', "\\")))
        .filter(|p| p.is_dir() && !is_symlink(p))
        .collect()
}

/// Locates standalone PC TFT `GameUserSettings.ini` under `%LOCALAPPDATA%\TFT\Saved\Config`.
pub fn find_tft_config() -> Option<PathBuf> {
    let local_app_data = std::env::var_os("LOCALAPPDATA")?;
    let base = PathBuf::from(local_app_data)
        .join("TFT")
        .join("Saved")
        .join("Config");
    ["WindowsClient", "Windows"]
        .iter()
        .map(|sub| base.join(sub).join("GameUserSettings.ini"))
        .find(|p| p.is_file() && !is_symlink(p))
}

/// Locates known League `game.cfg` strictly inside standard Riot install roots.
pub fn find_league_config() -> Option<PathBuf> {
    let candidates = [
        r"C:\Riot Games\League of Legends\Config\game.cfg",
        r"D:\Riot Games\League of Legends\Config\game.cfg",
        r"E:\Riot Games\League of Legends\Config\game.cfg",
    ];
    candidates
        .iter()
        .map(PathBuf::from)
        .find(|p| p.is_file() && !is_symlink(p))
}

/// Locates known Valorant `GameUserSettings.ini` files under `%LOCALAPPDATA%\VALORANT\Saved\Config`.
pub fn find_valorant_configs() -> Vec<PathBuf> {
    let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") else {
        return Vec::new();
    };
    let config_root = PathBuf::from(local_app_data)
        .join("VALORANT")
        .join("Saved")
        .join("Config");
    if !config_root.is_dir() {
        return Vec::new();
    }
    let mut results = Vec::new();
    if let Ok(entries) = fs::read_dir(&config_root) {
        for entry in entries.flatten() {
            let dir = entry.path();
            if !dir.is_dir() || is_symlink(&dir) {
                continue;
            }
            for sub in ["Windows", "WindowsClient"] {
                let candidate = dir.join(sub).join("GameUserSettings.ini");
                if candidate.is_file() && !is_symlink(&candidate) {
                    results.push(candidate);
                }
            }
        }
    }
    results
}

fn is_symlink(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(true)
}

/// Locates Riot game executables via `RiotClientInstalls.json` first, then standard `C/D/E:` paths.
pub fn find_game_exe(game: GameId) -> Option<PathBuf> {
    let rel = match game {
        GameId::Valorant => r"ShooterGame\Binaries\Win64\VALORANT-Win64-Shipping.exe",
        GameId::TeamfightTactics => r"TFT\Binaries\Win64\TFTClient-Win64-Shipping.exe",
        GameId::LeagueOfLegends => r"Game\League of Legends.exe",
    };

    for dir in read_riot_install_dirs() {
        let candidate = dir.join(rel);
        if candidate.is_file() && !is_symlink(&candidate) {
            return Some(candidate);
        }
    }

    let candidates: &[&str] = match game {
        GameId::Valorant => &[
            r"C:\Riot Games\VALORANT\live\ShooterGame\Binaries\Win64\VALORANT-Win64-Shipping.exe",
            r"D:\Riot Games\VALORANT\live\ShooterGame\Binaries\Win64\VALORANT-Win64-Shipping.exe",
            r"E:\Riot Games\VALORANT\live\ShooterGame\Binaries\Win64\VALORANT-Win64-Shipping.exe",
        ],
        GameId::TeamfightTactics => &[
            r"C:\Riot Games\Teamfight Tactics\Live\TFT\Binaries\Win64\TFTClient-Win64-Shipping.exe",
            r"D:\Riot Games\Teamfight Tactics\Live\TFT\Binaries\Win64\TFTClient-Win64-Shipping.exe",
            r"E:\Riot Games\Teamfight Tactics\Live\TFT\Binaries\Win64\TFTClient-Win64-Shipping.exe",
        ],
        GameId::LeagueOfLegends => &[
            r"C:\Riot Games\League of Legends\Game\League of Legends.exe",
            r"D:\Riot Games\League of Legends\Game\League of Legends.exe",
            r"E:\Riot Games\League of Legends\Game\League of Legends.exe",
        ],
    };
    candidates
        .iter()
        .map(PathBuf::from)
        .find(|p| p.is_file() && !is_symlink(p))
}

#[cfg(windows)]
pub fn read_gpu_high_perf_status(exe: Option<&Path>) -> bool {
    let Some(exe_path) = exe else {
        return false;
    };
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(key) =
        hkcu.open_subkey_with_flags(r"Software\Microsoft\DirectX\UserGpuPreferences", KEY_READ)
    else {
        return false;
    };
    let exe_str = exe_path.to_string_lossy().to_string();
    key.get_value::<String, _>(&exe_str)
        .is_ok_and(|val| val.contains("GpuPreference=2;"))
}

#[cfg(not(windows))]
pub fn read_gpu_high_perf_status(_exe: Option<&Path>) -> bool {
    false
}

pub fn apply_high_perf_gpu_for_game(
    game: GameId,
    store: &RollbackStore,
) -> AppResult<ActionResult> {
    let exe = find_game_exe(game).ok_or_else(|| {
        AppError::InvalidInput(format!(
            "Không tìm thấy file .exe của {} ở đường dẫn chuẩn (C/D/E:\\Riot Games).",
            game.display_name()
        ))
    })?;
    set_high_perf_gpu_preference(&exe, store)
}

#[cfg(windows)]
pub fn restore_gpu_preference_raw(exe_key: &str, prev_value: &str) -> AppResult<()> {
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let key =
        hkcu.open_subkey_with_flags(r"Software\Microsoft\DirectX\UserGpuPreferences", KEY_WRITE)?;
    if prev_value.is_empty() {
        if let Err(err) = key.delete_value(exe_key) {
            if err.kind() != std::io::ErrorKind::NotFound {
                return Err(AppError::Io(err.kind().to_string()));
            }
        }
    } else {
        key.set_value(exe_key, &prev_value)?;
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn restore_gpu_preference_raw(_exe_key: &str, _prev_value: &str) -> AppResult<()> {
    Err(AppError::UnsupportedPlatform)
}

pub fn get_graphics_overview() -> GraphicsOverview {
    // Queried first: the FPS-limit check below needs the display refresh rate it caches.
    let gpus = detect_gpus();
    let tft_fps_cap = read_tft_frame_cap();
    let val_exe = find_game_exe(GameId::Valorant);
    let lol_exe = find_game_exe(GameId::LeagueOfLegends);
    let tft_exe = find_game_exe(GameId::TeamfightTactics);
    GraphicsOverview {
        gpus,
        game_mode_enabled: read_game_mode_enabled(),
        hags_enabled: read_hags_enabled(),
        transparency_enabled: read_transparency_enabled(),
        valorant_config_found: !find_valorant_configs().is_empty(),
        league_config_found: find_league_config().is_some(),
        tft_config_found: find_tft_config().is_some(),
        valorant_exe_found: val_exe.is_some(),
        league_exe_found: lol_exe.is_some(),
        tft_exe_found: tft_exe.is_some(),
        valorant_gpu_high_perf: read_gpu_high_perf_status(val_exe.as_deref()),
        league_gpu_high_perf: read_gpu_high_perf_status(lol_exe.as_deref()),
        tft_gpu_high_perf: read_gpu_high_perf_status(tft_exe.as_deref()),
        valorant_preset: read_active_preset(GameId::Valorant),
        league_preset: read_active_preset(GameId::LeagueOfLegends),
        tft_preset: read_active_preset(GameId::TeamfightTactics),
        tft_fps_cap,
        tft_fps_cap_target: raised_frame_cap(tft_fps_cap),
    }
}

/// Returns strictly allow-listed, standard menu-exposed graphics key/value pairs grouped by INI
/// section for each preset. Never touches hidden engine flags, textures, fog, or anti-cheat files.
pub fn preset_ini_sections(
    game: GameId,
    preset: GraphicsPreset,
) -> Vec<(&'static str, BTreeMap<&'static str, &'static str>)> {
    let mut map = BTreeMap::new();
    match game {
        GameId::LeagueOfLegends => {
            match preset {
                GraphicsPreset::UltraLow => {
                    map.insert("ShadowQuality", "0");
                    map.insert("ShadowsEnabled", "0");
                    map.insert("EffectsQuality", "0");
                    map.insert("EnvironmentQuality", "0");
                    map.insert("CharacterQuality", "0");
                    map.insert("CharacterInking", "0");
                    map.insert("EnableFXAA", "0");
                    map.insert("WaitForVerticalSync", "0");
                    map.insert("EnableGrassSwaying", "0");
                }
                GraphicsPreset::CompetitiveFps => {
                    map.insert("ShadowQuality", "0");
                    map.insert("ShadowsEnabled", "0");
                    map.insert("EffectsQuality", "1");
                    map.insert("EnvironmentQuality", "1");
                    map.insert("CharacterQuality", "2");
                    map.insert("CharacterInking", "0");
                    map.insert("EnableFXAA", "0");
                    map.insert("WaitForVerticalSync", "0");
                    map.insert("EnableGrassSwaying", "0");
                }
                GraphicsPreset::Balanced => {
                    map.insert("ShadowQuality", "1");
                    map.insert("ShadowsEnabled", "1");
                    map.insert("EffectsQuality", "2");
                    map.insert("EnvironmentQuality", "2");
                    map.insert("CharacterQuality", "3");
                    map.insert("CharacterInking", "0");
                    map.insert("EnableFXAA", "0");
                    map.insert("WaitForVerticalSync", "0");
                    map.insert("EnableGrassSwaying", "0");
                }
                GraphicsPreset::Quality => {
                    map.insert("ShadowQuality", "3");
                    map.insert("ShadowsEnabled", "1");
                    map.insert("EffectsQuality", "3");
                    map.insert("EnvironmentQuality", "3");
                    map.insert("CharacterQuality", "4");
                    map.insert("CharacterInking", "1");
                    map.insert("EnableFXAA", "1");
                    map.insert("WaitForVerticalSync", "0");
                    map.insert("EnableGrassSwaying", "1");
                }
            }
            let mut general = BTreeMap::new();
            general.insert(
                "HideEyeCandy",
                if preset == GraphicsPreset::UltraLow {
                    "1"
                } else {
                    "0"
                },
            );
            vec![("Performance", map), ("General", general)]
        }
        GameId::TeamfightTactics => {
            match preset {
                GraphicsPreset::UltraLow => {
                    map.insert("sg.ResolutionQuality", "75.000000");
                    map.insert("sg.ViewDistanceQuality", "0");
                    map.insert("sg.AntiAliasingQuality", "0");
                    map.insert("sg.ShadowQuality", "0");
                    map.insert("sg.GlobalIlluminationQuality", "0");
                    map.insert("sg.ReflectionQuality", "0");
                    map.insert("sg.PostProcessQuality", "0");
                    map.insert("sg.TextureQuality", "0");
                    map.insert("sg.EffectsQuality", "0");
                    map.insert("sg.FoliageQuality", "0");
                    map.insert("sg.ShadingQuality", "0");
                }
                GraphicsPreset::CompetitiveFps => {
                    map.insert("sg.ResolutionQuality", "100.000000");
                    map.insert("sg.ViewDistanceQuality", "0");
                    map.insert("sg.AntiAliasingQuality", "0");
                    map.insert("sg.ShadowQuality", "0");
                    map.insert("sg.GlobalIlluminationQuality", "0");
                    map.insert("sg.ReflectionQuality", "0");
                    map.insert("sg.PostProcessQuality", "0");
                    map.insert("sg.TextureQuality", "1");
                    map.insert("sg.EffectsQuality", "0");
                    map.insert("sg.FoliageQuality", "0");
                    map.insert("sg.ShadingQuality", "0");
                }
                GraphicsPreset::Balanced => {
                    map.insert("sg.ResolutionQuality", "100.000000");
                    map.insert("sg.ViewDistanceQuality", "1");
                    map.insert("sg.AntiAliasingQuality", "1");
                    map.insert("sg.ShadowQuality", "1");
                    map.insert("sg.GlobalIlluminationQuality", "1");
                    map.insert("sg.ReflectionQuality", "1");
                    map.insert("sg.PostProcessQuality", "1");
                    map.insert("sg.TextureQuality", "2");
                    map.insert("sg.EffectsQuality", "1");
                    map.insert("sg.FoliageQuality", "1");
                    map.insert("sg.ShadingQuality", "1");
                }
                GraphicsPreset::Quality => {
                    map.insert("sg.ResolutionQuality", "100.000000");
                    map.insert("sg.ViewDistanceQuality", "3");
                    map.insert("sg.AntiAliasingQuality", "2");
                    map.insert("sg.ShadowQuality", "2");
                    map.insert("sg.GlobalIlluminationQuality", "2");
                    map.insert("sg.ReflectionQuality", "2");
                    map.insert("sg.PostProcessQuality", "2");
                    map.insert("sg.TextureQuality", "3");
                    map.insert("sg.EffectsQuality", "2");
                    map.insert("sg.FoliageQuality", "2");
                    map.insert("sg.ShadingQuality", "2");
                }
            }
            let mut tft_settings = BTreeMap::new();
            tft_settings.insert("bUseVSync", "False");
            vec![
                ("ScalabilityGroups", map),
                ("/Script/TFTSettings.TFTUserSettings", tft_settings),
            ]
        }
        GameId::Valorant => {
            match preset {
                GraphicsPreset::UltraLow => {
                    map.insert("sg.ResolutionQuality", "75.000000");
                    map.insert("sg.ViewDistanceQuality", "0");
                    map.insert("sg.AntiAliasingQuality", "0");
                    map.insert("sg.ShadowQuality", "0");
                    map.insert("sg.PostProcessQuality", "0");
                    map.insert("sg.TextureQuality", "0");
                    map.insert("sg.EffectsQuality", "0");
                    map.insert("sg.FoliageQuality", "0");
                    map.insert("sg.ShadingQuality", "0");
                }
                GraphicsPreset::CompetitiveFps => {
                    map.insert("sg.ResolutionQuality", "100.000000");
                    map.insert("sg.ViewDistanceQuality", "0");
                    map.insert("sg.AntiAliasingQuality", "0");
                    map.insert("sg.ShadowQuality", "0");
                    map.insert("sg.PostProcessQuality", "0");
                    map.insert("sg.TextureQuality", "0");
                    map.insert("sg.EffectsQuality", "0");
                    map.insert("sg.FoliageQuality", "0");
                    map.insert("sg.ShadingQuality", "0");
                }
                GraphicsPreset::Balanced => {
                    map.insert("sg.ResolutionQuality", "100.000000");
                    map.insert("sg.ViewDistanceQuality", "1");
                    map.insert("sg.AntiAliasingQuality", "1");
                    map.insert("sg.ShadowQuality", "1");
                    map.insert("sg.PostProcessQuality", "0");
                    map.insert("sg.TextureQuality", "2");
                    map.insert("sg.EffectsQuality", "1");
                    map.insert("sg.FoliageQuality", "0");
                    map.insert("sg.ShadingQuality", "1");
                }
                GraphicsPreset::Quality => {
                    map.insert("sg.ResolutionQuality", "100.000000");
                    map.insert("sg.ViewDistanceQuality", "3");
                    map.insert("sg.AntiAliasingQuality", "2");
                    map.insert("sg.ShadowQuality", "2");
                    map.insert("sg.PostProcessQuality", "2");
                    map.insert("sg.TextureQuality", "3");
                    map.insert("sg.EffectsQuality", "2");
                    map.insert("sg.FoliageQuality", "2");
                    map.insert("sg.ShadingQuality", "2");
                }
            }
            let mut val_settings = BTreeMap::new();
            val_settings.insert("bUseVSync", "False");
            vec![
                ("ScalabilityGroups", map),
                ("/Script/ShooterGame.ShooterGameUserSettings", val_settings),
            ]
        }
    }
}

fn flush_missing_keys(
    out_lines: &mut Vec<String>,
    applied_keys: &BTreeMap<&str, bool>,
    updates: &BTreeMap<&'static str, &'static str>,
) {
    if !applied_keys.values().any(|done| !*done) {
        return;
    }
    let mut trailing_blanks = Vec::new();
    while out_lines.last().is_some_and(|line| line.trim().is_empty()) {
        if let Some(blank) = out_lines.pop() {
            trailing_blanks.push(blank);
        }
    }
    for (k, done) in applied_keys {
        if !*done {
            if let Some(val) = updates.get(*k) {
                out_lines.push(format!("{k}={val}"));
            }
        }
    }
    trailing_blanks.reverse();
    out_lines.extend(trailing_blanks);
}

/// Patches only allow-listed keys inside a specific INI section while preserving all other lines.
pub fn patch_ini_section(
    original: &str,
    section_name: &str,
    updates: &BTreeMap<&'static str, &'static str>,
) -> String {
    let target_header = format!("[{section_name}]");
    let mut in_section = false;
    let mut section_found = false;
    let mut applied_keys: BTreeMap<&str, bool> = updates.keys().map(|k| (*k, false)).collect();
    let mut out_lines: Vec<String> = Vec::new();

    for line in original.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            if in_section {
                // Append any allow-listed keys that didn't already exist in the section.
                flush_missing_keys(&mut out_lines, &applied_keys, updates);
            }
            in_section = trimmed.eq_ignore_ascii_case(&target_header);
            if in_section {
                section_found = true;
            }
            out_lines.push(line.to_string());
            continue;
        }

        if in_section {
            if let Some((raw_key, _)) = trimmed.split_once('=') {
                let key = raw_key.trim();
                if let Some(new_val) = updates.get(key) {
                    out_lines.push(format!("{key}={new_val}"));
                    applied_keys.insert(key, true);
                    continue;
                }
            }
        }
        out_lines.push(line.to_string());
    }

    if in_section {
        flush_missing_keys(&mut out_lines, &applied_keys, updates);
    } else if !section_found {
        if !out_lines.is_empty() && !out_lines.last().is_some_and(|l| l.is_empty()) {
            out_lines.push(String::new());
        }
        out_lines.push(target_header);
        for (k, val) in updates {
            out_lines.push(format!("{k}={val}"));
        }
    }

    let mut result = out_lines.join("\r\n");
    result.push_str("\r\n");
    result
}

/// Patches allow-listed keys across multiple INI sections while preserving all other lines.
pub fn patch_ini_sections(
    original: &str,
    sections: &[(&'static str, BTreeMap<&'static str, &'static str>)],
) -> String {
    sections
        .iter()
        .fold(original.to_string(), |acc, (section, updates)| {
            patch_ini_section(&acc, section, updates)
        })
}

fn ini_values_match(actual: &str, expected: &str) -> bool {
    if actual.eq_ignore_ascii_case(expected) {
        return true;
    }
    match (actual.parse::<f32>(), expected.parse::<f32>()) {
        (Ok(a), Ok(b)) => (a - b).abs() < 0.01,
        _ => false,
    }
}

/// Every graphics config file ZapBoost would patch for `game`.
fn config_paths(game: GameId) -> Vec<PathBuf> {
    match game {
        GameId::Valorant => find_valorant_configs(),
        GameId::TeamfightTactics => find_tft_config().into_iter().collect(),
        GameId::LeagueOfLegends => find_league_config().into_iter().collect(),
    }
}

/// Returns the preset whose every key across every target section currently matches in `content`.
pub fn detect_preset(game: GameId, content: &str) -> Option<GraphicsPreset> {
    [
        GraphicsPreset::UltraLow,
        GraphicsPreset::CompetitiveFps,
        GraphicsPreset::Balanced,
        GraphicsPreset::Quality,
    ]
    .into_iter()
    .find(|preset| {
        let sections = preset_ini_sections(game, *preset);
        sections.iter().all(|(section, expected)| {
            let header = format!("[{section}]");
            let mut in_section = false;
            let mut current: BTreeMap<&str, &str> = BTreeMap::new();
            for line in content.lines().map(str::trim) {
                if line.starts_with('[') && line.ends_with(']') {
                    in_section = line.eq_ignore_ascii_case(&header);
                } else if in_section {
                    if let Some((key, value)) = line.split_once('=') {
                        current.insert(key.trim(), value.trim());
                    }
                }
            }
            expected.iter().all(|(key, value)| {
                current
                    .get(key)
                    .is_some_and(|actual| ini_values_match(actual, value))
            })
        })
    })
}

/// Reads the preset in effect from disk; `None` unless all of the game's config files agree.
fn read_active_preset(game: GameId) -> Option<GraphicsPreset> {
    let mut active = None;
    for path in config_paths(game) {
        let found = detect_preset(game, &fs::read_to_string(path).ok()?)?;
        if active.is_some_and(|preset| preset != found) {
            return None;
        }
        active = Some(found);
    }
    active
}

/// Refresh rate of the fastest active display, cached because querying it is slow. 0 = unknown.
static DISPLAY_HZ: AtomicU32 = AtomicU32::new(0);

/// Highest limit offered by TFT's own video settings that is known to be accepted.
const TFT_HIGH_FRAME_CAP: u32 = 120;

/// TFT stores its limit twice: as `FrameRateLimit` and inside the `GraphicsSettings` struct as
/// `PreferredFrameRateLimit`. Searching for the shorter name finds both.
const FRAME_LIMIT_KEY: &str = "FrameRateLimit=";

fn leading_number(text: &str) -> &str {
    let end = text
        .find(|c: char| !c.is_ascii_digit() && c != '.')
        .unwrap_or(text.len());
    &text[..end]
}

/// The lowest non-zero limit wins; `Some(0)` means the file says unlimited.
fn parse_frame_cap(content: &str) -> Option<u32> {
    let caps: Vec<u32> = content
        .match_indices(FRAME_LIMIT_KEY)
        .filter_map(|(at, key)| {
            leading_number(&content[at + key.len()..])
                .parse::<f32>()
                .ok()
        })
        .map(|cap| cap.round() as u32)
        .collect();
    caps.iter()
        .copied()
        .filter(|cap| *cap > 0)
        .min()
        .or(caps.first().copied())
}

/// Rewrites only the numbers of existing limits below `target`; every other byte is preserved.
fn raise_frame_caps(content: &str, target: u32) -> String {
    let mut out = String::with_capacity(content.len() + 4);
    let mut rest = content;
    while let Some(at) = rest.find(FRAME_LIMIT_KEY) {
        let (before, after) = rest.split_at(at + FRAME_LIMIT_KEY.len());
        out.push_str(before);
        let number = leading_number(after);
        match number.parse::<f32>() {
            Ok(cap) if cap > 0.0 && cap < target as f32 => {
                out.push_str(&format!("{target}.000000"));
            }
            _ => out.push_str(number),
        }
        rest = &after[number.len()..];
    }
    out.push_str(rest);
    out
}

pub fn read_tft_frame_cap() -> Option<u32> {
    parse_frame_cap(&fs::read_to_string(find_tft_config()?).ok()?)
}

fn raised_cap_for(cap: Option<u32>, display_hz: u32) -> Option<u32> {
    let cap = cap?;
    (display_hz >= TFT_HIGH_FRAME_CAP && cap > 0 && cap < TFT_HIGH_FRAME_CAP)
        .then_some(TFT_HIGH_FRAME_CAP)
}

/// The limit worth raising to, or `None` when the current one already suits the display.
pub fn raised_frame_cap(cap: Option<u32>) -> Option<u32> {
    raised_cap_for(cap, DISPLAY_HZ.load(Ordering::Relaxed))
}

/// Raises TFT's FPS limit for high-refresh displays. The caller ensures the game is closed.
pub fn raise_tft_frame_cap(store: &RollbackStore) -> AppResult<ActionResult> {
    let game = GameId::TeamfightTactics;
    let Some(target) = raised_frame_cap(read_tft_frame_cap()) else {
        return Err(AppError::InvalidInput(
            "Giới hạn FPS của TFT đã phù hợp với màn hình.".into(),
        ));
    };
    let backup_id = patch_game_configs(game, store, &format!("FPS {target}"), |original| {
        raise_frame_caps(original, target)
    })?;
    Ok(ActionResult {
        ok: true,
        message: format!("Đã nâng giới hạn TFT lên {target} FPS (đã sao lưu file gốc)."),
        bytes_freed: None,
        files_removed: None,
        backup_id,
    })
}

/// Backs up and rewrites every config file of `game`. The backup taken before the first
/// unrestored change is kept, so undo always returns to the player's own settings.
fn patch_game_configs(
    game: GameId,
    store: &RollbackStore,
    label: &str,
    patch: impl Fn(&str) -> String,
) -> AppResult<Option<i64>> {
    let targets = config_paths(game);
    if targets.is_empty() {
        return Err(AppError::InvalidInput(format!(
            "Không tìm thấy file cấu hình của {}. Hãy mở game ít nhất 1 lần để game tạo file cấu hình.",
            game.display_name()
        )));
    }

    let backup_dir = app_data_dir()?.join("backups");
    fs::create_dir_all(&backup_dir)?;
    let mut last_backup_id = None;

    for (idx, path) in targets.iter().enumerate() {
        if is_symlink(path) {
            return Err(AppError::PolicyBlocked(
                "Refusing to modify symlinked game config file.".into(),
            ));
        }
        let original = fs::read_to_string(path)?;
        let tweak_key = format!("{}:{idx}", game.as_str());
        let backup_file = backup_dir.join(format!("{}-{idx}.ini.bak", game.as_str()));
        if !backup_file.is_file() || !store.has_active_snapshot("graphics_config", &tweak_key)? {
            safe_atomic_write(&backup_file, &original)?;
        }

        let id = store.record_snapshot(
            "graphics_config",
            &tweak_key,
            &path.to_string_lossy(),
            label,
        )?;
        safe_atomic_write(path, &patch(&original))?;
        last_backup_id = Some(id);
    }
    Ok(last_backup_id)
}

/// Applies a safe graphics preset to LoL/TFT (`game.cfg`) or Valorant (`GameUserSettings.ini`).
/// Always verifies backup succeeds before atomic replacement.
pub fn apply_graphics_preset(
    game: GameId,
    preset: GraphicsPreset,
    store: &RollbackStore,
) -> AppResult<ActionResult> {
    let sections = preset_ini_sections(game, preset);
    // A 60 FPS limit would defeat the point of the low/highest-FPS presets.
    let frame_cap = (game == GameId::TeamfightTactics
        && matches!(
            preset,
            GraphicsPreset::UltraLow | GraphicsPreset::CompetitiveFps
        ))
    .then(|| raised_frame_cap(read_tft_frame_cap()))
    .flatten();
    let last_backup_id = patch_game_configs(game, store, &format!("{preset:?}"), |original| {
        let patched = patch_ini_sections(original, &sections);
        match frame_cap {
            Some(target) => raise_frame_caps(&patched, target),
            None => patched,
        }
    })?;

    Ok(ActionResult {
        ok: true,
        message: format!(
            "Đã áp dụng mức \"{}\" cho {} (đã sao lưu file gốc).",
            match preset {
                GraphicsPreset::UltraLow => "Siêu nhẹ (Máy yếu)",
                GraphicsPreset::CompetitiveFps => "FPS cao nhất",
                GraphicsPreset::Balanced => "Cân bằng",
                GraphicsPreset::Quality => "Hình đẹp",
            },
            game.display_name()
        ),
        bytes_freed: None,
        files_removed: None,
        backup_id: last_backup_id,
    })
}

/// Sets Windows High Performance GPU preference (`GpuPreference=2;`) for an existing Riot game executable.
#[cfg(windows)]
pub fn set_high_perf_gpu_preference(
    exe_path: &Path,
    store: &RollbackStore,
) -> AppResult<ActionResult> {
    if !exe_path.is_file() || is_symlink(exe_path) {
        return Err(AppError::InvalidInput("Game executable not found.".into()));
    }
    let file_name = exe_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if file_name != GameId::Valorant.process_name().to_ascii_lowercase()
        && file_name != GameId::TeamfightTactics.process_name().to_ascii_lowercase()
        && file_name != GameId::LeagueOfLegends.process_name().to_ascii_lowercase()
    {
        return Err(AppError::PolicyBlocked(
            "Only supported Riot game executables are allowed.".into(),
        ));
    }

    let exe_str = exe_path.to_string_lossy().to_string();
    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let (key, _) = hkcu.create_subkey(r"Software\Microsoft\DirectX\UserGpuPreferences")?;
    let prev: String = key.get_value(&exe_str).unwrap_or_default();
    let next = "GpuPreference=2;";
    let id = store.record_snapshot("graphics_gpu", &exe_str, &prev, next)?;
    key.set_value(&exe_str, &next)?;

    Ok(ActionResult {
        ok: true,
        message: "Đã đặt GPU hiệu năng cao (High Performance) cho game.".into(),
        bytes_freed: None,
        files_removed: None,
        backup_id: Some(id),
    })
}

#[cfg(not(windows))]
pub fn set_high_perf_gpu_preference(
    _exe_path: &Path,
    _store: &RollbackStore,
) -> AppResult<ActionResult> {
    Err(AppError::UnsupportedPlatform)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patches_only_allowlisted_ini_keys_and_preserves_others() {
        let sample = "[General]\r\nLanguage=vi_VN\r\n\r\n[Performance]\r\nShadowQuality=3\r\nCustomUserKey=42\r\n";
        let sections =
            preset_ini_sections(GameId::LeagueOfLegends, GraphicsPreset::CompetitiveFps);
        let patched = patch_ini_sections(sample, &sections);
        assert!(patched.contains("Language=vi_VN"));
        assert!(patched.contains("CustomUserKey=42"));
        assert!(patched.contains("ShadowQuality=0"));
        assert!(patched.contains("WaitForVerticalSync=0"));
        assert!(patched.contains("EffectsQuality=1"));
    }

    #[test]
    fn applies_ultra_low_settings_for_lol() {
        let sample = "[General]\r\nLanguage=vi_VN\r\n\r\n[Performance]\r\nShadowQuality=2\r\nEffectsQuality=2\r\nEnvironmentQuality=2\r\nCharacterQuality=2\r\n";
        let sections = preset_ini_sections(GameId::LeagueOfLegends, GraphicsPreset::UltraLow);
        let patched = patch_ini_sections(sample, &sections);
        assert!(patched.contains("[General]\r\nLanguage=vi_VN\r\nHideEyeCandy=1\r\n\r\n[Performance]"));
        let (_, perf_section) = patched.split_once("[Performance]").unwrap();
        assert!(!perf_section.contains("HideEyeCandy"));
        assert!(perf_section.contains("ShadowQuality=0"));
        assert!(perf_section.contains("ShadowsEnabled=0"));
        assert!(perf_section.contains("EffectsQuality=0"));
        assert!(perf_section.contains("EnvironmentQuality=0"));
        assert!(perf_section.contains("CharacterQuality=0"));
        assert!(perf_section.contains("CharacterInking=0"));
        assert!(perf_section.contains("EnableFXAA=0"));
        assert!(perf_section.contains("WaitForVerticalSync=0"));
        assert!(perf_section.contains("EnableGrassSwaying=0"));
    }

    #[test]
    fn infers_gpu_vendor_names() {
        assert_eq!(infer_gpu_vendor("NVIDIA GeForce RTX 4060"), "NVIDIA");
        assert_eq!(infer_gpu_vendor("AMD Radeon RX 7600"), "AMD");
        assert_eq!(infer_gpu_vendor("Intel(R) Iris(R) Xe Graphics"), "Intel");
    }

    #[test]
    fn detects_only_a_fully_applied_preset() {
        let sample =
            "[Other]\r\nsg.ShadowQuality=9\r\n\r\n[ScalabilityGroups]\r\nsg.ShadowQuality=3\r\n";
        for game in [
            GameId::Valorant,
            GameId::TeamfightTactics,
            GameId::LeagueOfLegends,
        ] {
            assert_eq!(detect_preset(game, sample), None);
            for preset in [
                GraphicsPreset::UltraLow,
                GraphicsPreset::CompetitiveFps,
                GraphicsPreset::Balanced,
                GraphicsPreset::Quality,
            ] {
                let sections = preset_ini_sections(game, preset);
                let patched = patch_ini_sections(sample, &sections);
                assert_eq!(detect_preset(game, &patched), Some(preset));
                let edited = patched.replace("ShadowQuality=", "ShadowQuality=7");
                assert_eq!(detect_preset(game, &edited), None);
            }
        }
    }

    #[test]
    fn detects_ultra_low_with_short_float_and_distinguishes_from_competitive() {
        for game in [GameId::Valorant, GameId::TeamfightTactics] {
            let ultra_sections = preset_ini_sections(game, GraphicsPreset::UltraLow);
            let ultra_patched = patch_ini_sections("", &ultra_sections);
            let shortened = ultra_patched.replace("75.000000", "75").replace("False", "false");
            assert_eq!(detect_preset(game, &shortened), Some(GraphicsPreset::UltraLow));

            let comp_sections = preset_ini_sections(game, GraphicsPreset::CompetitiveFps);
            let comp_patched = patch_ini_sections("", &comp_sections);
            assert_eq!(
                detect_preset(game, &comp_patched),
                Some(GraphicsPreset::CompetitiveFps)
            );
            assert_ne!(detect_preset(game, &ultra_patched), detect_preset(game, &comp_patched));
        }
    }

    #[test]
    fn raises_only_low_tft_frame_limits() {
        let sample = "[/Script/TFTSettings.TFTUserSettings]\r\nFrameRateLimit=60.000000\r\nGraphicsSettings=(bPerformanceMode=False,PreferredFrameRateLimit=60.000000,UIScale=0.730000)\r\nVersion=5\r\n";
        assert_eq!(parse_frame_cap(sample), Some(60));
        let raised = raise_frame_caps(sample, 120);
        assert_eq!(raised, sample.replace("60.000000", "120.000000"));
        assert_eq!(parse_frame_cap(&raised), Some(120));

        for untouched in [
            "FrameRateLimit=0.000000\n",
            "FrameRateLimit=144.0",
            "Other=60\n",
            "",
        ] {
            assert_eq!(raise_frame_caps(untouched, 120), untouched);
        }
        assert_eq!(parse_frame_cap("FrameRateLimit=0.000000"), Some(0));
        assert_eq!(parse_frame_cap("Other=60"), None);

        assert_eq!(raised_cap_for(Some(60), 144), Some(120));
        assert_eq!(raised_cap_for(Some(60), 60), None);
        assert_eq!(raised_cap_for(Some(120), 144), None);
        assert_eq!(raised_cap_for(Some(0), 144), None);
        assert_eq!(raised_cap_for(None, 144), None);
    }

    #[test]
    fn patches_standalone_tft_scalability_without_touching_tft_settings() {
        let sample = "[/Script/TFTSettings.TFTUserSettings]\r\nFrameRateLimit=60.000000\r\n\r\n[ScalabilityGroups]\r\nsg.ShadowQuality=2\r\nsg.EffectsQuality=2\r\n";
        let sections =
            preset_ini_sections(GameId::TeamfightTactics, GraphicsPreset::CompetitiveFps);
        let patched = patch_ini_sections(sample, &sections);
        assert!(patched.contains("FrameRateLimit=60.000000"));
        assert!(patched.contains("sg.ShadowQuality=0"));
        assert!(patched.contains("sg.EffectsQuality=0"));
        assert!(patched.contains("sg.GlobalIlluminationQuality=0"));
        assert!(patched.contains("sg.TextureQuality=1"));
        assert!(patched.contains("bUseVSync=False"));

        let ultra_sections =
            preset_ini_sections(GameId::TeamfightTactics, GraphicsPreset::UltraLow);
        let ultra_patched = patch_ini_sections(sample, &ultra_sections);
        assert!(ultra_patched.contains("FrameRateLimit=60.000000"));
        assert!(ultra_patched.contains("sg.ResolutionQuality=75.000000"));
        assert!(ultra_patched.contains("sg.TextureQuality=0"));
        assert!(ultra_patched.contains("bUseVSync=False"));
    }
}
