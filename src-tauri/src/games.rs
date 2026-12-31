use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;

#[cfg(windows)]
use winreg::{enums::*, RegKey};

use crate::detector::ProcessMonitor;
use crate::error::{AppError, AppResult};
use crate::graphics;
use crate::models::GameId;
use crate::rollback::RollbackStore;

const KEY_KNOWN_GAMES: &str = "known_games";
const KEY_BOOST_OFF: &str = "boost_off_games";
const RIOT_GAMES: [GameId; 3] = [
    GameId::Valorant,
    GameId::TeamfightTactics,
    GameId::LeagueOfLegends,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GameSource {
    Riot,
    Steam,
    Epic,
    /// Recognised by the Windows Game Bar the last time it was played.
    Windows,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InstalledGame {
    pub name: String,
    pub source: GameSource,
    /// Set only for games RiotBoost can tune.
    pub riot_id: Option<GameId>,
    pub install_dir: PathBuf,
    /// Whether playing it triggers Auto-Boost.
    pub boost: bool,
}

/// What the process monitor needs to recognise a running game.
#[derive(Debug, Clone)]
pub struct WatchedGame {
    pub name: String,
    pub dir: PathBuf,
    pub boost: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameScan {
    pub games: Vec<InstalledGame>,
    /// True the first time RiotBoost ever looks, i.e. right after it was installed.
    pub first_scan: bool,
    /// Names that were not there at the previous scan.
    pub new_games: Vec<String>,
}

/// Returns the value of a `"key"  "value"` line from Steam's VDF text format.
fn vdf_value(line: &str, key: &str) -> Option<String> {
    let mut parts = line.trim().split('"');
    let (_, found_key, _, value) = (parts.next()?, parts.next()?, parts.next()?, parts.next()?);
    found_key
        .eq_ignore_ascii_case(key)
        .then(|| value.replace(r"\\", r"\"))
}

fn steam_library_dirs(library_folders_vdf: &str) -> Vec<PathBuf> {
    library_folders_vdf
        .lines()
        .filter_map(|line| vdf_value(line, "path"))
        .map(PathBuf::from)
        .collect()
}

/// Programs sold on game stores that run all day; treating them as games would keep the
/// PC boosted forever.
fn is_store_tool(name: &str) -> bool {
    [
        "Steamworks",
        "Proton",
        "Steam Linux Runtime",
        "SteamVR",
        "Wallpaper Engine",
        "Soundpad",
        "Lossless Scaling",
        "OBS Studio",
        "Blender",
        "3DMark",
        "Borderless Gaming",
        "DisplayFusion",
        "Aseprite",
        "Krita",
    ]
    .iter()
    .any(|tool| name.starts_with(tool))
}

/// Reads the name and folder of a Steam app manifest.
fn parse_steam_manifest(acf: &str) -> Option<(String, String)> {
    let field = |key: &str| acf.lines().find_map(|line| vdf_value(line, key));
    let (name, dir) = (field("name")?, field("installdir")?);
    let is_plain_folder = !dir.is_empty() && !dir.contains(['/', '\\', ':']) && dir != "..";
    (!is_store_tool(&name) && is_plain_folder).then_some((name, dir))
}

/// Reads an Epic Games manifest, skipping engines, add-ons and other non-game entries.
fn parse_epic_manifest(json: &str) -> Option<(String, PathBuf)> {
    let item: serde_json::Value = serde_json::from_str(json).ok()?;
    let is_game = item
        .get("AppCategories")?
        .as_array()?
        .iter()
        .any(|category| category.as_str() == Some("games"));
    let name = item.get("DisplayName")?.as_str()?.trim();
    let dir = item.get("InstallLocation")?.as_str()?;
    (is_game && !name.is_empty()).then(|| (name.to_string(), PathBuf::from(dir)))
}

fn files_with_extension(dir: &Path, extension: &str) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|found| found.eq_ignore_ascii_case(extension))
        })
        .collect()
}

fn riot_games() -> Vec<InstalledGame> {
    RIOT_GAMES
        .into_iter()
        .filter_map(|id| {
            Some(InstalledGame {
                name: id.display_name().into(),
                source: GameSource::Riot,
                riot_id: Some(id),
                install_dir: graphics::find_game_exe(id)?.parent()?.to_path_buf(),
                boost: true,
            })
        })
        .collect()
}

#[cfg(windows)]
fn steam_games() -> Vec<InstalledGame> {
    let Some(root) = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(r"Software\Valve\Steam", KEY_READ)
        .and_then(|key| key.get_value::<String, _>("SteamPath"))
        .ok()
        .map(PathBuf::from)
    else {
        return Vec::new();
    };
    let mut libraries = fs::read_to_string(root.join("steamapps").join("libraryfolders.vdf"))
        .map(|vdf| steam_library_dirs(&vdf))
        .unwrap_or_default();
    if libraries.is_empty() {
        libraries.push(root);
    }
    libraries
        .into_iter()
        .map(|library| library.join("steamapps"))
        .flat_map(|apps| {
            files_with_extension(&apps, "acf")
                .into_iter()
                .filter_map(|file| parse_steam_manifest(&fs::read_to_string(file).ok()?))
                .map(|(name, dir)| InstalledGame {
                    name,
                    source: GameSource::Steam,
                    riot_id: None,
                    install_dir: apps.join("common").join(dir),
                    boost: true,
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

fn epic_games() -> Vec<InstalledGame> {
    let Some(program_data) = std::env::var_os("PROGRAMDATA").map(PathBuf::from) else {
        return Vec::new();
    };
    let manifests = program_data.join(r"Epic\EpicGamesLauncher\Data\Manifests");
    files_with_extension(&manifests, "item")
        .into_iter()
        .filter_map(|file| parse_epic_manifest(&fs::read_to_string(file).ok()?))
        .map(|(name, install_dir)| InstalledGame {
            name,
            source: GameSource::Epic,
            riot_id: None,
            install_dir,
            boost: true,
        })
        .collect()
}

/// Games installed outside a known launcher, from the list Windows keeps for Game Mode.
#[cfg(windows)]
fn windows_games() -> Vec<InstalledGame> {
    let Ok(children) = RegKey::predef(HKEY_CURRENT_USER)
        .open_subkey_with_flags(r"System\GameConfigStore\Children", KEY_READ)
    else {
        return Vec::new();
    };
    children
        .enum_keys()
        .flatten()
        .filter_map(|name| {
            let entry = children.open_subkey_with_flags(name, KEY_READ).ok()?;
            let exe = PathBuf::from(entry.get_value::<String, _>("MatchedExeFullPath").ok()?);
            if !exe.is_file() {
                return None;
            }
            Some(InstalledGame {
                name: exe.file_stem()?.to_str()?.to_string(),
                source: GameSource::Windows,
                riot_id: None,
                install_dir: exe.parent()?.to_path_buf(),
                boost: true,
            })
        })
        .collect()
}

#[cfg(not(windows))]
fn steam_games() -> Vec<InstalledGame> {
    Vec::new()
}

#[cfg(not(windows))]
fn windows_games() -> Vec<InstalledGame> {
    Vec::new()
}

/// Lower-cased with one separator style, so paths from different launchers compare equal.
fn path_key(path: &Path) -> String {
    let mut key = path
        .to_string_lossy()
        .replace('/', "\\")
        .to_ascii_lowercase();
    while key.ends_with('\\') {
        key.pop();
    }
    key.push('\\');
    key
}

pub fn is_inside(path: &Path, dir: &Path) -> bool {
    path_key(path).starts_with(&path_key(dir))
}

/// Keeps the first entry for each folder, so launcher names win over bare file names.
fn without_duplicates(found: Vec<InstalledGame>) -> Vec<InstalledGame> {
    let mut games: Vec<InstalledGame> = Vec::new();
    for game in found {
        let seen = games.iter().any(|kept| {
            is_inside(&game.install_dir, &kept.install_dir)
                || is_inside(&kept.install_dir, &game.install_dir)
        });
        if !seen {
            games.push(game);
        }
    }
    games
}

/// Looks up installed games in launcher records only; it never crawls the disk or runs anything.
pub fn list_installed_games() -> Vec<InstalledGame> {
    let mut found = riot_games();
    let mut others = steam_games();
    others.extend(epic_games());
    others.extend(windows_games());
    others.retain(|game| game.install_dir.is_dir());
    found.extend(others);
    without_duplicates(found)
}

fn boost_off_names(store: &RollbackStore) -> Vec<String> {
    store
        .get_setting(KEY_BOOST_OFF)
        .ok()
        .flatten()
        .and_then(|raw| serde_json::from_str(&raw).ok())
        .unwrap_or_default()
}

/// Rescans installed games and tells the monitor which ones to watch for. Cheap enough to
/// repeat, so games installed while RiotBoost is running are picked up too.
pub fn refresh_watched_games(
    monitor: &ProcessMonitor,
    store: &RollbackStore,
) -> Vec<InstalledGame> {
    let off = boost_off_names(store);
    let mut games = list_installed_games();
    for game in &mut games {
        game.boost = game.riot_id.is_some() || !off.contains(&game.name);
    }
    monitor.set_watched_games(
        games
            .iter()
            .filter(|game| game.riot_id.is_none())
            .map(|game| WatchedGame {
                name: game.name.clone(),
                dir: game.install_dir.clone(),
                boost: game.boost,
            })
            .collect(),
    );
    games
}

/// Remembers whether an installed non-Riot game should trigger Auto-Boost.
pub fn set_game_boost(
    name: &str,
    enabled: bool,
    monitor: &ProcessMonitor,
    store: &RollbackStore,
) -> AppResult<()> {
    let is_known = list_installed_games()
        .iter()
        .any(|game| game.riot_id.is_none() && game.name == name);
    if !is_known {
        return Err(AppError::InvalidInput(
            "Không thấy game này trong máy.".into(),
        ));
    }
    store_boost_choice(name, enabled, store)?;
    refresh_watched_games(monitor, store);
    Ok(())
}

fn store_boost_choice(name: &str, enabled: bool, store: &RollbackStore) -> AppResult<()> {
    let mut off = boost_off_names(store);
    off.retain(|other| other != name);
    if !enabled {
        off.push(name.to_string());
    }
    store.set_setting(KEY_BOOST_OFF, &serde_json::json!(off).to_string())
}

/// Compares `games` with the names remembered from last time, then remembers the new list.
pub fn record_scan(games: Vec<InstalledGame>, store: &RollbackStore) -> AppResult<GameScan> {
    let known: Option<Vec<String>> = store
        .get_setting(KEY_KNOWN_GAMES)?
        .and_then(|raw| serde_json::from_str(&raw).ok());
    let names: Vec<String> = games.iter().map(|game| game.name.clone()).collect();
    let new_games = match &known {
        Some(known) => names
            .iter()
            .filter(|name| !known.contains(name))
            .cloned()
            .collect(),
        None => Vec::new(),
    };
    if known.as_ref() != Some(&names) {
        store.set_setting(KEY_KNOWN_GAMES, &serde_json::json!(names).to_string())?;
    }
    Ok(GameScan {
        games,
        first_scan: known.is_none(),
        new_games,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn game(name: &str, dir: &str) -> InstalledGame {
        InstalledGame {
            name: name.into(),
            source: GameSource::Steam,
            riot_id: None,
            install_dir: PathBuf::from(dir),
            boost: true,
        }
    }

    #[test]
    fn reads_steam_libraries_and_manifests() {
        let libraries = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t\t\"label\"\t\t\"\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\Games\"\n\t}\n}";
        assert_eq!(
            steam_library_dirs(libraries),
            [
                PathBuf::from(r"C:\Program Files (x86)\Steam"),
                PathBuf::from(r"D:\Games")
            ]
        );

        let manifest = |name: &str, dir: &str| {
            format!("\"AppState\"\n{{\n\t\"appid\"\t\t\"1\"\n\t\"name\"\t\t\"{name}\"\n\t\"installdir\"\t\t\"{dir}\"\n}}")
        };
        assert_eq!(
            parse_steam_manifest(&manifest("Goose Goose Duck", "Goose Goose Duck")),
            Some(("Goose Goose Duck".into(), "Goose Goose Duck".into()))
        );
        for (name, dir) in [
            ("Steamworks Common Redistributables", "Steamworks Shared"),
            ("Proton 9.0", "Proton 9.0"),
            ("Wallpaper Engine", "wallpaper_engine"),
            ("Evil", "..\\\\..\\\\Windows"),
            ("Evil", ".."),
            ("Empty", ""),
        ] {
            assert_eq!(parse_steam_manifest(&manifest(name, dir)), None, "{name}");
        }
        assert_eq!(parse_steam_manifest(""), None);
    }

    #[test]
    fn reads_only_games_from_epic_manifests() {
        let game = r#"{"DisplayName":"Wildgate","InstallLocation":"C:\\Epic\\Wildgate","AppCategories":["public","games"]}"#;
        assert_eq!(
            parse_epic_manifest(game),
            Some(("Wildgate".into(), PathBuf::from(r"C:\Epic\Wildgate")))
        );
        let engine = r#"{"DisplayName":"Unreal Engine","InstallLocation":"C:\\UE","AppCategories":["engines"]}"#;
        assert_eq!(parse_epic_manifest(engine), None);
        assert_eq!(parse_epic_manifest("not json"), None);
    }

    #[test]
    fn merges_the_same_folder_from_several_sources() {
        let merged = without_duplicates(vec![
            game(
                "Goose Goose Duck",
                r"C:\Steam\steamapps\common\Goose Goose Duck",
            ),
            game("ggd", "c:/steam/steamapps/common/goose goose duck/"),
            game("inner", r"C:\Steam\steamapps\common\Goose Goose Duck\bin"),
            game("Goose", r"C:\Steam\steamapps\common\Goose"),
        ]);
        let names: Vec<&str> = merged.iter().map(|g| g.name.as_str()).collect();
        assert_eq!(names, ["Goose Goose Duck", "Goose"]);
    }

    #[test]
    fn remembers_games_excluded_from_boosting() {
        let store = RollbackStore::open_in_memory().expect("in-memory db");
        assert!(boost_off_names(&store).is_empty());
        store_boost_choice("A", false, &store).expect("saved");
        store_boost_choice("A", false, &store).expect("saved");
        store_boost_choice("B", false, &store).expect("saved");
        assert_eq!(boost_off_names(&store), ["A", "B"]);
        store_boost_choice("A", true, &store).expect("saved");
        assert_eq!(boost_off_names(&store), ["B"]);
    }

    #[test]
    fn announces_games_once() {
        let store = RollbackStore::open_in_memory().expect("in-memory db");
        let first = record_scan(vec![game("A", r"C:\A")], &store).expect("scan");
        assert!(first.first_scan && first.new_games.is_empty());

        let both = vec![game("A", r"C:\A"), game("B", r"C:\B")];
        let second = record_scan(both.clone(), &store).expect("scan");
        assert!(!second.first_scan);
        assert_eq!(second.new_games, ["B"]);
        assert!(record_scan(both, &store)
            .expect("scan")
            .new_games
            .is_empty());
    }
}
