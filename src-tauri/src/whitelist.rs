/// Compile-time immutable blacklist of processes that ZapBoost MUST NEVER
/// suspend, lower priority of, terminate, or modify in any way.
/// Protects anti-cheat software, Riot games, and core Windows OS stability.
/// A trailing `*` covers every name that starts this way.
pub const PROTECTED_PROCESSES: &[&str] = &[
    // Riot Vanguard & Riot Games (NEVER touch)
    "vgc.exe",
    "vgtray.exe",
    "vgk.sys",
    "riotclientservices.exe",
    "riotclientcrashhandler.exe",
    "riotclientux.exe",
    "riot client.exe",
    "valorant.exe",
    "valorant-win64-shipping.exe",
    "tftclient.exe",
    "tftclient-win64-shipping.exe",
    "league of legends.exe",
    "leagueclient.exe",
    "leagueclientux.exe",
    "leagueclientuxrender.exe",
    "leaguecrashhandler.exe",
    // Anti-cheat of other games (NEVER touch). Some install a copy per game, such as
    // BEService_pubg.exe.
    "easyanticheat*",
    "beservice*",
    "eaanticheat*",
    "sguard64.exe",
    "sguardsvc64.exe",
    "faceitservice.exe",
    "faceitclient.exe",
    "gamemon.des",
    "gamemon64.des",
    "blackcipher*",
    "pnkbstra.exe",
    "pnkbstrb.exe",
    // Critical Windows OS processes
    "system",
    "system idle process",
    "idle",
    "memory compression",
    "secure system",
    "registry",
    "smss.exe",
    "csrss.exe",
    "wininit.exe",
    "winlogon.exe",
    "services.exe",
    "lsass.exe",
    "svchost.exe",
    "dwm.exe",
    "explorer.exe",
    "fontdrvhost.exe",
    "audiodg.exe",
    "sihost.exe",
    "taskhostw.exe",
    "conhost.exe",
    "ctfmon.exe",
    "msmpeng.exe",
    "securityhealthservice.exe",
    "nissrv.exe",
    "shellexperiencehost.exe",
    "startmenuexperiencehost.exe",
    "searchhost.exe",
    "textinputhost.exe",
    "runtimebroker.exe",
    "applicationframehost.exe",
    "lockapp.exe",
    "taskmgr.exe",
    // Self. WebView2 draws ZapBoost's own window, and other apps run it under the same name.
    "zapboost.exe",
    "riotboost.exe",
    "msedgewebview2.exe",
];

/// Apps commonly known to run GPU hardware acceleration / heavy overlays while gaming.
pub const GPU_ACCEL_HINT_APPS: &[&str] = &[
    "chrome.exe",
    "chrome-headless-shell.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "opera.exe",
    "discord.exe",
    "zalo.exe",
    "chatgpt.exe",
    "claude.exe",
    "spotify.exe",
    "steamwebhelper.exe",
    "overwolf.exe",
    "epicgameslauncher.exe",
];

/// Returns `true` when a process name matches the immutable protected list (case-insensitive).
pub fn is_protected_process(process_name: &str) -> bool {
    let lower = process_name.trim().to_ascii_lowercase();
    PROTECTED_PROCESSES
        .iter()
        .any(|entry| match entry.strip_suffix('*') {
            Some(start) => lower.starts_with(start),
            None => *entry == lower,
        })
}

/// Returns `true` if a process is likely consuming GPU acceleration / background bandwidth.
pub fn is_gpu_accel_hint(process_name: &str) -> bool {
    let lower = process_name.trim().to_ascii_lowercase();
    GPU_ACCEL_HINT_APPS.iter().any(|entry| *entry == lower)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn protects_vanguard_and_riot_games_case_insensitively() {
        assert!(is_protected_process("vgc.exe"));
        assert!(is_protected_process("VGC.EXE"));
        assert!(is_protected_process("VALORANT-Win64-Shipping.exe"));
        assert!(is_protected_process("TFTClient-Win64-Shipping.exe"));
        assert!(is_protected_process("TFTClient.exe"));
        assert!(is_protected_process("Riot Client.exe"));
        assert!(is_protected_process("League of Legends.exe"));
        assert!(is_protected_process("RiotClientServices.exe"));
        assert!(is_protected_process("csrss.exe"));
        assert!(is_protected_process("lsass.exe"));
    }

    #[test]
    fn protects_other_anti_cheats_and_its_own_window() {
        for name in [
            "EasyAntiCheat.exe",
            "EasyAntiCheat_EOS.exe",
            "BEService.exe",
            "BEService_pubg.exe",
            "EAAntiCheat.GameService.exe",
            "SGuard64.exe",
            "BlackCipher64.aes",
            "msedgewebview2.exe",
        ] {
            assert!(is_protected_process(name), "{name}");
        }
        assert!(!is_protected_process("msedge.exe"));
        assert!(!is_protected_process("faceit.exe"));
    }

    #[test]
    fn does_not_block_normal_background_browsers() {
        assert!(!is_protected_process("chrome.exe"));
        assert!(!is_protected_process("spotify.exe"));
        assert!(is_gpu_accel_hint("chrome.exe"));
        assert!(is_gpu_accel_hint("Discord.exe"));
    }
}
