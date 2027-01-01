use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use crate::error::{AppError, AppResult};
use crate::models::{
    ActionResult, GameId, GpuInfo, GraphicsOverview, GraphicsPreset, RollbackEntry,
};
use crate::optimizer::{read_game_mode_enabled, read_transparency_enabled};
use crate::rollback::RollbackStore;
use crate::security::{
    app_data_dir, ensure_contained_no_symlink, run_system_binary, safe_atomic_write, SystemBinary,
};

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
        .map(|sub| base.join(sub).join(USER_SETTINGS))
        .find(|p| p.is_file() && !is_symlink(p))
}

/// League's own folder, which holds `Game`, `Config` and `Logs`.
pub fn league_root() -> Option<PathBuf> {
    let exe = find_game_exe(GameId::LeagueOfLegends)?;
    Some(exe.parent()?.parent()?.to_path_buf())
}

/// Locates League's `game.cfg`, beside the installed game or in the standard Riot folders.
pub fn find_league_config() -> Option<PathBuf> {
    let standard = ["C", "D", "E"]
        .map(|drive| PathBuf::from(format!(r"{drive}:\Riot Games\League of Legends")));
    league_root()
        .into_iter()
        .chain(standard)
        .map(|root| root.join("Config").join("game.cfg"))
        .find(|p| p.is_file() && !is_symlink(p))
}

/// Locates a settings file in every account folder under `%LOCALAPPDATA%\VALORANT\Saved\Config`.
fn find_valorant_files(name: &str) -> Vec<PathBuf> {
    let Some(local_app_data) = std::env::var_os("LOCALAPPDATA") else {
        return Vec::new();
    };
    let config_root = PathBuf::from(local_app_data)
        .join("VALORANT")
        .join("Saved")
        .join("Config");
    let Ok(accounts) = fs::read_dir(&config_root) else {
        return Vec::new();
    };
    accounts
        .flatten()
        .map(|account| account.path())
        .filter(|dir| dir.is_dir() && !is_symlink(dir))
        .flat_map(|dir| ["Windows", "WindowsClient"].map(|sub| dir.join(sub).join(name)))
        .filter(|file| file.is_file() && !is_symlink(file))
        .collect()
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
        valorant_config_found: !find_valorant_files(USER_SETTINGS).is_empty(),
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

/// A value for each preset, in the order of `PRESETS`.
type PerPreset = [&'static str; 4];
/// Settings of one INI section.
type Section = (&'static str, &'static [(&'static str, PerPreset)]);

const PRESETS: [GraphicsPreset; 4] = [
    GraphicsPreset::UltraLow,
    GraphicsPreset::CompetitiveFps,
    GraphicsPreset::Balanced,
    GraphicsPreset::Quality,
];

/// Leaves the player's own choice alone.
const KEEP: &str = "";

// Only options from the games' own menus and the engine levels behind them. Hidden engine flags,
// fog and anti-cheat files are never touched.

const LEAGUE: &[Section] = &[
    (
        "Performance",
        &[
            ("ShadowQuality", ["0", "0", "1", "3"]),
            ("ShadowsEnabled", ["0", "0", "1", "1"]),
            ("EffectsQuality", ["0", "1", "2", "3"]),
            ("EnvironmentQuality", ["0", "1", "2", "3"]),
            ("CharacterQuality", ["0", "2", "3", "4"]),
            ("CharacterInking", ["0", "0", "0", "1"]),
            ("EnableFXAA", ["0", "0", "0", "1"]),
            ("WaitForVerticalSync", ["0", "0", "0", "0"]),
            ("EnableGrassSwaying", ["0", "0", "0", "1"]),
        ],
    ),
    ("General", &[("HideEyeCandy", ["1", "0", "0", "0"])]),
];

const VALORANT: &[Section] = &[
    (
        "ScalabilityGroups",
        &[
            ("sg.ViewDistanceQuality", ["0", "0", "1", "3"]),
            ("sg.AntiAliasingQuality", ["0", "0", "1", "2"]),
            ("sg.ShadowQuality", ["0", "0", "1", "2"]),
            ("sg.PostProcessQuality", ["0", "0", "0", "2"]),
            ("sg.TextureQuality", ["0", "0", "2", "3"]),
            ("sg.EffectsQuality", ["0", "0", "1", "2"]),
            ("sg.FoliageQuality", ["0", "0", "0", "2"]),
            ("sg.ShadingQuality", ["0", "0", "1", "2"]),
        ],
    ),
    (
        "/Script/ShooterGame.ShooterGameUserSettings",
        &[(V_SYNC, ["False"; 4])],
    ),
];

/// What the player sees in Valorant's video menu.
const VALORANT_MENU: &[Section] = &[(
    "Settings",
    &[
        ("EAresIntSettingName::MaterialQuality", ["0", "0", "1", "2"]),
        ("EAresIntSettingName::TextureQuality", ["0", "0", "1", "2"]),
        ("EAresIntSettingName::DetailQuality", ["0", "0", "1", "2"]),
        ("EAresIntSettingName::UIQuality", ["0", "0", "1", "2"]),
        ("EAresIntSettingName::AntiAliasing", ["0", "0", "1", "2"]),
        (
            "EAresIntSettingName::AnisotropicFiltering",
            ["1", "4", "8", "16"],
        ),
        (
            "EAresBoolSettingName::ShadowsEnabled",
            ["False", "False", "True", "True"],
        ),
        (
            "EAresBoolSettingName::ImproveClarity",
            ["False", KEEP, KEEP, KEEP],
        ),
    ],
)];

/// Every engine level follows `QualitySettingPreset` below.
const TFT_LEVEL: PerPreset = ["0", "0", "1", "2"];
const TFT_RESOLUTION: PerPreset = ["75", "100", "100", "100"];
const TFT_SETTINGS: &str = "/Script/TFTSettings.TFTUserSettings";

const TFT: &[Section] = &[
    (
        "ScalabilityGroups",
        &[
            ("sg.ResolutionQuality", TFT_RESOLUTION),
            ("sg.ViewDistanceQuality", TFT_LEVEL),
            ("sg.AntiAliasingQuality", TFT_LEVEL),
            ("sg.ShadowQuality", TFT_LEVEL),
            ("sg.GlobalIlluminationQuality", TFT_LEVEL),
            ("sg.ReflectionQuality", TFT_LEVEL),
            ("sg.PostProcessQuality", TFT_LEVEL),
            ("sg.TextureQuality", TFT_LEVEL),
            ("sg.EffectsQuality", TFT_LEVEL),
            ("sg.FoliageQuality", TFT_LEVEL),
            ("sg.ShadingQuality", TFT_LEVEL),
            ("sg.LandscapeQuality", TFT_LEVEL),
        ],
    ),
    (TFT_SETTINGS, &[(V_SYNC, ["False"; 4])]),
];

/// TFT keeps the player's choice in one line, `GraphicsSettings=(Name=Value,...)`, and sets the
/// engine levels from it. Changing only those levels lasts until the game writes its file again.
const TFT_GRAPHICS: &str = "GraphicsSettings";
const TFT_FIELDS: &[(&str, PerPreset)] = &[
    ("bPerformanceMode", ["True", "False", "False", "False"]),
    ("bDynamicShadowsEnabled", ["False", "False", "True", "True"]),
    ("QualitySettingPreset", TFT_LEVEL),
    ("RenderResolutionScale", TFT_RESOLUTION),
    // TFT also rates the PC at every start. With 1 it keeps the player's choice over that rating.
    ("AutomaticGraphicsMode", ["1"; 4]),
];

/// Unreal Engine leaves out settings that are at their default, which for V-Sync is off.
const V_SYNC: &str = "bUseVSync";

/// The config files that presets change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ConfigFile {
    League,
    Tft,
    /// Engine levels of one Valorant account.
    Valorant,
    /// Menu options of one Valorant account. Riot syncs crosshair, sensitivity and the like with
    /// the account, but graphics options stay on the PC.
    ValorantMenu,
}

impl ConfigFile {
    fn sections(self) -> &'static [Section] {
        match self {
            Self::League => LEAGUE,
            Self::Tft => TFT,
            Self::Valorant => VALORANT,
            Self::ValorantMenu => VALORANT_MENU,
        }
    }

    /// The plain `key=value` settings of `preset`, per INI section.
    fn settings(self, preset: GraphicsPreset) -> Vec<(&'static str, Settings<'static>)> {
        self.sections()
            .iter()
            .map(|(section, keys)| (*section, pick(keys, preset)))
            .collect()
    }
}

type Settings<'a> = BTreeMap<&'a str, &'a str>;

fn pick(keys: &[(&'static str, PerPreset)], preset: GraphicsPreset) -> Settings<'static> {
    let column = PRESETS.iter().position(|p| *p == preset).unwrap_or(0);
    keys.iter()
        .map(|(key, values)| (*key, values[column]))
        .filter(|(_, value)| *value != KEEP)
        .collect()
}

/// The inside of a `(Name=Value,...)` value, split at its commas.
fn struct_parts(value: &str) -> Vec<&str> {
    let value = value.trim();
    value
        .strip_prefix('(')
        .and_then(|rest| rest.strip_suffix(')'))
        .unwrap_or(value)
        .split(',')
        .filter(|part| !part.is_empty())
        .collect()
}

/// Changes fields of a `(Name=Value,...)` value, adds missing ones and keeps the rest as it is.
fn patch_struct(value: &str, updates: &Settings) -> String {
    let mut parts: Vec<String> = struct_parts(value).into_iter().map(String::from).collect();
    for (name, new) in updates {
        let field = format!("{name}={new}");
        let known = parts.iter_mut().find(|part| {
            part.split_once('=')
                .is_some_and(|(known, _)| known.trim() == *name)
        });
        match known {
            Some(part) => *part = field,
            None => parts.push(field),
        }
    }
    format!("({})", parts.join(","))
}

fn read_section<'a>(content: &'a str, section: &str) -> Settings<'a> {
    let header = format!("[{section}]");
    let mut in_section = false;
    let mut values = BTreeMap::new();
    for line in content.lines().map(str::trim) {
        if line.starts_with('[') && line.ends_with(']') {
            in_section = line.eq_ignore_ascii_case(&header);
        } else if in_section {
            if let Some((key, value)) = line.split_once('=') {
                values.insert(key.trim(), value.trim());
            }
        }
    }
    values
}

fn patch_preset(file: ConfigFile, preset: GraphicsPreset, original: &str) -> String {
    let patched = patch_ini_sections(original, &file.settings(preset));
    if file != ConfigFile::Tft {
        return patched;
    }
    let current = read_section(original, TFT_SETTINGS);
    let graphics = patch_struct(
        current.get(TFT_GRAPHICS).copied().unwrap_or_default(),
        &pick(TFT_FIELDS, preset),
    );
    patch_ini_section(
        &patched,
        TFT_SETTINGS,
        &BTreeMap::from([(TFT_GRAPHICS, graphics.as_str())]),
    )
}

fn flush_missing_keys(
    out_lines: &mut Vec<String>,
    applied_keys: &BTreeMap<&str, bool>,
    updates: &Settings,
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
fn patch_ini_section(original: &str, section_name: &str, updates: &Settings) -> String {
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
fn patch_ini_sections(original: &str, sections: &[(&str, Settings)]) -> String {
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
fn config_files(game: GameId) -> Vec<(ConfigFile, PathBuf)> {
    let found = |kind: ConfigFile, paths: Vec<PathBuf>| paths.into_iter().map(move |p| (kind, p));
    match game {
        GameId::Valorant => found(ConfigFile::Valorant, find_valorant_files(USER_SETTINGS))
            .chain(found(
                ConfigFile::ValorantMenu,
                find_valorant_files(VALORANT_MENU_FILE),
            ))
            .collect(),
        GameId::TeamfightTactics => {
            found(ConfigFile::Tft, find_tft_config().into_iter().collect()).collect()
        }
        GameId::LeagueOfLegends => found(
            ConfigFile::League,
            find_league_config().into_iter().collect(),
        )
        .collect(),
    }
}

/// Returns the preset whose every setting is in effect in `content`.
fn detect_preset(file: ConfigFile, content: &str) -> Option<GraphicsPreset> {
    let has = |current: &Settings, wanted: &Settings| {
        wanted.iter().all(|(key, value)| match current.get(key) {
            Some(actual) => ini_values_match(actual, value),
            None => *key == V_SYNC,
        })
    };
    PRESETS.into_iter().find(|preset| {
        if file == ConfigFile::Tft {
            let current = read_section(content, TFT_SETTINGS);
            let graphics: Settings =
                struct_parts(current.get(TFT_GRAPHICS).copied().unwrap_or_default())
                    .into_iter()
                    .filter_map(|part| part.split_once('='))
                    .collect();
            return has(&graphics, &pick(TFT_FIELDS, *preset))
                && has(&current, &BTreeMap::from([(V_SYNC, "False")]));
        }
        file.settings(*preset)
            .iter()
            .all(|(section, wanted)| has(&read_section(content, section), wanted))
    })
}

/// Reads the preset in effect from disk; `None` unless all accounts of the game agree.
fn read_active_preset(game: GameId) -> Option<GraphicsPreset> {
    let mut files = config_files(game);
    // The menu is what the player sees; the engine levels beside it only follow.
    if files
        .iter()
        .any(|(file, _)| *file == ConfigFile::ValorantMenu)
    {
        files.retain(|(file, _)| *file == ConfigFile::ValorantMenu);
    }
    let mut active = None;
    for (file, path) in files {
        let found = detect_preset(file, &fs::read_to_string(path).ok()?)?;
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
    let backup_id = patch_game_configs(game, store, &format!("FPS {target}"), |_, original| {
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

/// Names of the config files ZapBoost may write to.
const USER_SETTINGS: &str = "GameUserSettings.ini";
const VALORANT_MENU_FILE: &str = "RiotUserSettings.ini";
const LEAGUE_SETTINGS: &str = "game.cfg";

const BACKUP_CATEGORY: &str = "graphics_config";

fn backup_name(game: GameId, slot: usize) -> String {
    format!("{}-{slot}.ini.bak", game.as_str())
}

/// Takes apart the key of an undo entry for a config file, e.g. `valorant:0`.
fn parse_config_key(tweak_key: &str) -> Option<(GameId, usize)> {
    let (owner, slot) = tweak_key.split_once(':')?;
    let game = GameId::ALL
        .into_iter()
        .find(|game| game.as_str() == owner)?;
    Some((game, slot.parse().ok()?))
}

/// The game whose config file this undo entry is about, if it is about one.
pub fn config_owner(entry: &RollbackEntry) -> Option<GameId> {
    (entry.category == BACKUP_CATEGORY)
        .then(|| parse_config_key(&entry.tweak_key))?
        .map(|(game, _)| game)
}

/// Picks the numbered backup for `path`: the one that already holds its original, or a free one.
/// Going by position would mix files up once another account signs in and the list changes.
/// Returns the number and whether the original is saved there.
fn backup_slot(active: &[RollbackEntry], game: GameId, path: &str) -> (usize, bool) {
    let slots: Vec<(usize, &str)> = active
        .iter()
        .filter(|entry| entry.category == BACKUP_CATEGORY)
        .filter_map(|entry| {
            let (owner, slot) = parse_config_key(&entry.tweak_key)?;
            (owner == game).then_some((slot, entry.previous_value.as_str()))
        })
        .collect();
    if let Some((slot, _)) = slots
        .iter()
        .find(|(_, known)| known.eq_ignore_ascii_case(path))
    {
        return (*slot, true);
    }
    let free = (0..)
        .find(|slot| slots.iter().all(|(used, _)| used != slot))
        .unwrap_or_default();
    (free, false)
}

/// Backs up and rewrites every config file of `game`. The backup taken before the first
/// unrestored change is kept, so undo always returns to the player's own settings.
fn patch_game_configs(
    game: GameId,
    store: &RollbackStore,
    label: &str,
    patch: impl Fn(ConfigFile, &str) -> String,
) -> AppResult<Option<i64>> {
    let targets = config_files(game);
    if targets.is_empty() {
        return Err(AppError::InvalidInput(format!(
            "Không tìm thấy file cấu hình của {}. Hãy mở game ít nhất 1 lần để game tạo file cấu hình.",
            game.display_name()
        )));
    }

    let backup_dir = app_data_dir()?.join("backups");
    fs::create_dir_all(&backup_dir)?;
    rewrite_files(game, targets, &backup_dir, store, label, patch)
}

fn rewrite_files(
    game: GameId,
    targets: Vec<(ConfigFile, PathBuf)>,
    backup_dir: &Path,
    store: &RollbackStore,
    label: &str,
    patch: impl Fn(ConfigFile, &str) -> String,
) -> AppResult<Option<i64>> {
    // Read everything first, so an unreadable file stops the change before it starts.
    let mut changes = Vec::new();
    for (file, path) in targets {
        if is_symlink(&path) {
            return Err(AppError::PolicyBlocked(
                "Refusing to modify symlinked game config file.".into(),
            ));
        }
        let original = fs::read_to_string(&path)?;
        let patched = patch(file, &original);
        changes.push((path, original, patched));
    }

    let mut last_backup_id = None;
    for (path, original, patched) in changes {
        let path_text = path.to_string_lossy();
        let (slot, is_saved) = backup_slot(&store.list_active()?, game, &path_text);
        let backup_file = backup_dir.join(backup_name(game, slot));
        if !is_saved || !backup_file.is_file() {
            safe_atomic_write(&backup_file, &original)?;
        }

        let snapshot = store.record_snapshot(
            BACKUP_CATEGORY,
            &format!("{}:{slot}", game.as_str()),
            &path_text,
            label,
        )?;
        if let Err(err) = safe_atomic_write(&path, &patched) {
            let _ = store.cancel_snapshot(&snapshot);
            return Err(err);
        }
        last_backup_id = Some(snapshot.id);
    }
    Ok(last_backup_id)
}

/// Writes the saved original back to the config file at `path`. The caller ensures the game is
/// closed, because it would overwrite the file when it exits.
pub fn restore_config(tweak_key: &str, path: &str) -> AppResult<()> {
    restore_file(&app_data_dir()?.join("backups"), tweak_key, path)
}

fn restore_file(backup_dir: &Path, tweak_key: &str, path: &str) -> AppResult<()> {
    let target = PathBuf::from(path);
    let is_config = target
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| {
            [USER_SETTINGS, VALORANT_MENU_FILE, LEAGUE_SETTINGS]
                .iter()
                .any(|known| name.eq_ignore_ascii_case(known))
        });
    let (Some((game, slot)), true) = (parse_config_key(tweak_key), is_config) else {
        return Err(AppError::PolicyBlocked(
            "Undo entry does not name a known game config file.".into(),
        ));
    };
    if !target.exists() {
        // The game or the account is gone, and the change with it.
        return Ok(());
    }
    if is_symlink(&target) {
        return Err(AppError::PolicyBlocked(
            "Refusing to modify symlinked game config file.".into(),
        ));
    }
    let backup =
        ensure_contained_no_symlink(backup_dir, &backup_dir.join(backup_name(game, slot)))?;
    safe_atomic_write(&target, &fs::read_to_string(backup)?)
}

/// Applies a safe graphics preset to the game's own config files.
/// Always verifies backup succeeds before atomic replacement.
pub fn apply_graphics_preset(
    game: GameId,
    preset: GraphicsPreset,
    store: &RollbackStore,
) -> AppResult<ActionResult> {
    // A 60 FPS limit would defeat the point of the low/highest-FPS presets.
    let frame_cap = (game == GameId::TeamfightTactics
        && matches!(
            preset,
            GraphicsPreset::UltraLow | GraphicsPreset::CompetitiveFps
        ))
    .then(|| raised_frame_cap(read_tft_frame_cap()))
    .flatten();
    let last_backup_id =
        patch_game_configs(game, store, &format!("{preset:?}"), |file, original| {
            let patched = patch_preset(file, preset, original);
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
    let snapshot = store.record_snapshot("graphics_gpu", &exe_str, &prev, next)?;
    key.set_value(&exe_str, &next)?;
    let _ = store.close_if_original("graphics_gpu", &exe_str, next);

    Ok(ActionResult {
        ok: true,
        message: "Đã đặt GPU hiệu năng cao (High Performance) cho game.".into(),
        bytes_freed: None,
        files_removed: None,
        backup_id: Some(snapshot.id),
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

    /// As TFT writes it, including settings ZapBoost has no business with.
    const TFT_FILE: &str = "[/Script/TFTSettings.TFTUserSettings]\r\nFrameRateLimit=60.000000\r\nGraphicsSettings=(bBatterySaverMode=False,bPerformanceMode=False,bDynamicShadowsEnabled=True,PreferredFrameRateLimit=60.000000,QualitySettingPreset=1,RenderResolutionScale=100,AutomaticGraphicsMode=1,UIScale=1.190000)\r\n\r\n[ScalabilityGroups]\r\nsg.ResolutionQuality=100\r\nsg.ShadowQuality=1\r\nsg.LandscapeQuality=1\r\n";
    const VALORANT_MENU_TEXT: &str = "[Settings]\r\nEAresFloatSettingName::MouseSensitivity=0.4\r\nEAresIntSettingName::MaterialQuality=2\r\nEAresIntSettingName::AntiAliasing=2\r\nEAresBoolSettingName::ImproveClarity=True\r\nEAresStringSettingName::SavedCrosshairProfileData={\"profiles\":[{\"name\":\"a=b\"}]}\r\n";

    #[test]
    fn patches_only_allowlisted_ini_keys_and_preserves_others() {
        let sample = "[General]\r\nLanguage=vi_VN\r\n\r\n[Performance]\r\nShadowQuality=3\r\nCustomUserKey=42\r\n";
        let patched = patch_preset(ConfigFile::League, GraphicsPreset::CompetitiveFps, sample);
        for line in [
            "Language=vi_VN",
            "CustomUserKey=42",
            "ShadowQuality=0",
            "WaitForVerticalSync=0",
            "EffectsQuality=1",
        ] {
            assert!(patched.contains(line), "{line}");
        }
    }

    #[test]
    fn puts_league_settings_into_their_own_sections() {
        let sample = "[General]\r\nLanguage=vi_VN\r\n\r\n[Performance]\r\nShadowQuality=2\r\n";
        let patched = patch_preset(ConfigFile::League, GraphicsPreset::UltraLow, sample);
        let general = read_section(&patched, "General");
        assert_eq!(general.get("HideEyeCandy"), Some(&"1"));
        assert_eq!(general.get("Language"), Some(&"vi_VN"));
        let performance = read_section(&patched, "Performance");
        assert_eq!(performance.get("HideEyeCandy"), None);
        assert!(performance.values().all(|value| *value == "0"));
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
        for file in [
            ConfigFile::League,
            ConfigFile::Tft,
            ConfigFile::Valorant,
            ConfigFile::ValorantMenu,
        ] {
            assert_eq!(detect_preset(file, sample), None, "{file:?}");
            for preset in PRESETS {
                let patched = patch_preset(file, preset, sample);
                // The two lowest presets share Valorant's engine levels; its menu tells them apart.
                let expected = match (file, preset) {
                    (ConfigFile::Valorant, GraphicsPreset::CompetitiveFps) => {
                        GraphicsPreset::UltraLow
                    }
                    _ => preset,
                };
                assert_eq!(detect_preset(file, &patched), Some(expected), "{file:?}");
                let again = patch_preset(file, preset, &patched);
                assert_eq!(again, patched, "applying twice changes nothing more");
            }
        }

        let patched = patch_preset(ConfigFile::League, GraphicsPreset::Balanced, sample);
        let edited = patched.replace("EffectsQuality=2", "EffectsQuality=7");
        assert_eq!(detect_preset(ConfigFile::League, &edited), None);
    }

    #[test]
    fn changes_the_line_tft_takes_its_level_from() {
        assert_eq!(
            detect_preset(ConfigFile::Tft, TFT_FILE),
            Some(GraphicsPreset::Balanced),
            "what the player picked in the game"
        );

        let low = patch_preset(ConfigFile::Tft, GraphicsPreset::UltraLow, TFT_FILE);
        assert!(low.contains(
            "GraphicsSettings=(bBatterySaverMode=False,bPerformanceMode=True,bDynamicShadowsEnabled=False,PreferredFrameRateLimit=60.000000,QualitySettingPreset=0,RenderResolutionScale=75,AutomaticGraphicsMode=1,UIScale=1.190000)\r\n"
        ));
        let levels = read_section(&low, "ScalabilityGroups");
        assert_eq!(levels.get("sg.ResolutionQuality"), Some(&"75"));
        assert_eq!(levels.get("sg.LandscapeQuality"), Some(&"0"));

        // TFT drops settings that are at their default and writes numbers its own way.
        let rewritten = low.replace("bUseVSync=False\r\n", "").replace(
            "RenderResolutionScale=75",
            "RenderResolutionScale=75.000000",
        );
        assert_eq!(
            detect_preset(ConfigFile::Tft, &rewritten),
            Some(GraphicsPreset::UltraLow)
        );
        let with_v_sync = low.replace("bUseVSync=False", "bUseVSync=True");
        assert_eq!(detect_preset(ConfigFile::Tft, &with_v_sync), None);

        // What older versions did: only the engine levels, which the game then set back.
        let levels_only = TFT_FILE.replace("sg.ShadowQuality=1", "sg.ShadowQuality=0");
        assert_eq!(
            detect_preset(ConfigFile::Tft, &levels_only),
            Some(GraphicsPreset::Balanced)
        );
    }

    #[test]
    fn keeps_unknown_parts_of_a_settings_line() {
        let updates = BTreeMap::from([("Level", "0"), ("New", "True")]);
        assert_eq!(
            patch_struct("(Sizes=(1,2,3),Level=2,Name=\"a,b\")", &updates),
            "(Sizes=(1,2,3),Level=0,Name=\"a,b\",New=True)"
        );
        assert_eq!(patch_struct("", &updates), "(Level=0,New=True)");
    }

    #[test]
    fn changes_only_graphics_in_the_valorant_menu() {
        let fast = patch_preset(
            ConfigFile::ValorantMenu,
            GraphicsPreset::CompetitiveFps,
            VALORANT_MENU_TEXT,
        );
        let values = read_section(&fast, "Settings");
        for (key, value) in [
            ("EAresIntSettingName::MaterialQuality", "0"),
            ("EAresIntSettingName::AntiAliasing", "0"),
            ("EAresIntSettingName::AnisotropicFiltering", "4"),
            ("EAresBoolSettingName::ShadowsEnabled", "False"),
            // Not part of this preset, and not graphics.
            ("EAresBoolSettingName::ImproveClarity", "True"),
            ("EAresFloatSettingName::MouseSensitivity", "0.4"),
        ] {
            assert_eq!(values.get(key), Some(&value), "{key}");
        }
        assert!(fast.contains("SavedCrosshairProfileData={\"profiles\":[{\"name\":\"a=b\"}]}\r\n"));

        let lowest = patch_preset(ConfigFile::ValorantMenu, GraphicsPreset::UltraLow, &fast);
        assert!(lowest.contains("EAresBoolSettingName::ImproveClarity=False\r\n"));
        assert_eq!(
            detect_preset(ConfigFile::ValorantMenu, &lowest),
            Some(GraphicsPreset::UltraLow)
        );
    }

    #[test]
    fn restores_each_account_from_its_own_backup() {
        let dir = std::env::temp_dir().join(format!("zapboost-config-{}", std::process::id()));
        let backups = dir.join("backups");
        fs::create_dir_all(&backups).expect("test dir");
        let account = |name: &str, text: &str| {
            let path = dir.join(name).join(VALORANT_MENU_FILE);
            fs::create_dir_all(path.parent().expect("parent")).expect("account dir");
            fs::write(&path, text).expect("settings");
            path
        };
        let store = RollbackStore::open_in_memory().expect("in-memory db");
        let apply = |paths: &[&PathBuf], label: &str| {
            let targets = paths
                .iter()
                .map(|path| (ConfigFile::ValorantMenu, path.to_path_buf()))
                .collect();
            rewrite_files(
                GameId::Valorant,
                targets,
                &backups,
                &store,
                label,
                |_, _| label.to_string(),
            )
            .expect("applied");
        };

        let main = account("bbb", "main");
        apply(&[&main], "first");
        // A second account signs in and sorts before the first one.
        let second = account("aaa", "second");
        apply(&[&second, &main], "again");
        assert_eq!(fs::read_to_string(&main).expect("read"), "again");

        let entries = store.list_active().expect("list");
        assert_eq!(entries.len(), 2, "one per file");
        for entry in &entries {
            restore_file(&backups, &entry.tweak_key, &entry.previous_value).expect("restored");
        }
        assert_eq!(fs::read_to_string(&main).expect("read"), "main");
        assert_eq!(fs::read_to_string(&second).expect("read"), "second");

        // Nothing is left to undo once the account folder is gone.
        fs::remove_dir_all(dir.join("aaa")).expect("removed");
        for entry in &entries {
            restore_file(&backups, &entry.tweak_key, &entry.previous_value).expect("no error");
        }
        let elsewhere = dir.join("win.ini").to_string_lossy().into_owned();
        assert!(restore_file(&backups, "valorant:0", &elsewhere).is_err());
        assert!(restore_file(&backups, "valorant:x", &main.to_string_lossy()).is_err());
        fs::remove_dir_all(&dir).expect("cleanup");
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
}
