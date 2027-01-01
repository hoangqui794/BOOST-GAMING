use std::net::{SocketAddr, TcpStream};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::adapters::Adapters;
use crate::error::{AppError, AppResult};
use crate::models::{ActionResult, DnsPreset, LivePingPoint, NetworkTweaksStatus, PreviewChange};
use crate::rollback::RollbackStore;
use crate::security::{
    is_elevated, is_safe_adapter_name, is_valid_uuid, run_system_binary, SystemBinary,
};

#[cfg(windows)]
use winreg::{enums::*, RegKey};

const QOS_ROOT_PATH: &str = r"SOFTWARE\Policies\Microsoft\Windows\QoS";
// These names predate the rename to ZapBoost; existing policies are found and removed by them.
const QOS_POLICY_VALORANT: &str = "RiotBoost_Valorant";
const QOS_POLICY_LEAGUE: &str = "RiotBoost_League";
const QOS_POLICY_TFT: &str = "RiotBoost_TFT";
/// By default Windows marks packets only on the network of a company domain, which would leave QoS
/// without effect on a home PC. This value widens it to every network and is read at startup.
const QOS_SCOPE_PATH: &str = r"SYSTEM\CurrentControlSet\Services\Tcpip\QoS";
const QOS_SCOPE_VALUE: &str = "Do not use NLA";
const QOS_EVERY_NETWORK: &str = "1";
/// Stored in place of a registry value that did not exist.
const MISSING: &str = "missing";
const MULTIMEDIA_PROFILE_PATH: &str =
    r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Multimedia\SystemProfile";
const TCPIP_INTERFACES_PATH: &str =
    r"SYSTEM\CurrentControlSet\Services\Tcpip\Parameters\Interfaces";

const NETWORK_CONNECTIONS_PATH: &str =
    r"SYSTEM\CurrentControlSet\Control\Network\{4D36E972-E325-11CE-BFC1-08002BE10318}";

const PUBLIC_PRESETS: &[DnsPreset] = &[
    DnsPreset::Cloudflare,
    DnsPreset::Google,
    DnsPreset::Quad9,
    DnsPreset::OpenDns,
];

fn round2(val: f64) -> f64 {
    (val * 100.0).round() / 100.0
}

/// Runs a single fast TCP port-53 RTT sample for the live Ping/Jitter sparkline monitor.
pub fn probe_single_ping(preset: DnsPreset) -> LivePingPoint {
    let target_ip = preset
        .servers()
        .map(|(primary, _)| primary)
        .unwrap_or("1.1.1.1");
    let timestamp_unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0);
    let Ok(addr) = format!("{target_ip}:53").parse::<SocketAddr>() else {
        return LivePingPoint {
            timestamp_unix,
            rtt_ms: None,
        };
    };
    let start = Instant::now();
    let rtt_ms = match TcpStream::connect_timeout(&addr, Duration::from_millis(1200)) {
        Ok(stream) => {
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            drop(stream);
            Some(round2(ms))
        }
        Err(_) => None,
    };
    LivePingPoint {
        timestamp_unix,
        rtt_ms,
    }
}

fn is_braced_uuid(name: &str) -> bool {
    name.len() == 38 && name.starts_with('{') && name.ends_with('}') && is_valid_uuid(&name[1..37])
}

#[cfg(windows)]
fn interface_has_active_ipv4(key: &RegKey) -> bool {
    if let Ok(ip) = key.get_value::<String, _>("DhcpIPAddress") {
        let trimmed = ip.trim();
        if !trimmed.is_empty() && trimmed != "0.0.0.0" {
            return true;
        }
    }
    if let Ok(ips) = key.get_value::<Vec<String>, _>("IPAddress") {
        if ips.iter().any(|ip| {
            let trimmed = ip.trim();
            !trimmed.is_empty() && trimmed != "0.0.0.0"
        }) {
            return true;
        }
    }
    false
}

/// Maps manually configured IPv4 DNS servers to a preset. No servers means DHCP decides.
fn classify_dns(servers: &[String]) -> Option<DnsPreset> {
    let Some((first, rest)) = servers.split_first() else {
        return Some(DnsPreset::Dhcp);
    };
    PUBLIC_PRESETS.iter().copied().find(|preset| {
        preset.servers().is_some_and(|(primary, secondary)| {
            first == primary && rest.iter().all(|server| server == secondary)
        })
    })
}

/// Whether `servers` are still the ones of the preset that was `applied`. A VPN may have put its
/// own in their place since.
fn is_still_set(servers: &[String], applied: &str) -> bool {
    classify_dns(servers).is_some_and(|preset| preset.label() == applied)
}

/// Splits a Windows `NameServer` registry value, which separates entries by comma or space.
fn split_dns_servers(raw: &str) -> Vec<String> {
    raw.split([',', ' '])
        .map(str::trim)
        .filter(|server| !server.is_empty())
        .map(str::to_string)
        .collect()
}

/// Local IPv4 of the adapter on the default route. Connecting a UDP socket sends no packets.
#[cfg(windows)]
fn default_route_ipv4() -> Option<String> {
    let socket = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect("1.1.1.1:53").ok()?;
    Some(socket.local_addr().ok()?.ip().to_string())
}

/// Registry settings of the PC's own card in use, even when a VPN runs over it; `None` when offline.
#[cfg(windows)]
fn active_adapter_key(adapters: &Adapters) -> Option<RegKey> {
    let guid = &adapters.active()?.guid;
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(format!(r"{TCPIP_INTERFACES_PATH}\{guid}"), KEY_READ)
        .ok()
}

/// The first DNS server handed out by the network, usually the provider's or the router.
#[cfg(windows)]
pub fn provider_dns_server() -> Option<std::net::Ipv4Addr> {
    let key = active_adapter_key(&Adapters::read())?;
    let raw: String = key.get_value("DhcpNameServer").ok()?;
    valid_ipv4_list(&raw).first()?.parse().ok()
}

#[cfg(not(windows))]
pub fn provider_dns_server() -> Option<std::net::Ipv4Addr> {
    None
}

/// Changes when the PC moves to another network or a VPN connects; `None` when offline.
#[cfg(windows)]
pub fn network_fingerprint() -> Option<String> {
    let key = active_adapter_key(&Adapters::read())?;
    let text = |name: &str| key.get_value::<String, _>(name).unwrap_or_default();
    Some(format!(
        "{}|{}|{}",
        default_route_ipv4()?,
        text("DhcpServer"),
        text("DhcpNameServer")
    ))
}

#[cfg(not(windows))]
pub fn network_fingerprint() -> Option<String> {
    None
}

/// Reads manually set DNS servers of the PC's own card in use; empty when DHCP supplies them,
/// `None` when offline or the card cannot be identified.
#[cfg(windows)]
fn read_static_dns(adapters: &Adapters) -> Option<Vec<String>> {
    let adapter = active_adapter_key(adapters)?;
    // Windows 11 Settings may store servers per network profile instead of per adapter.
    let mut servers = Vec::new();
    for value in ["NameServer", "ProfileNameServer"] {
        let raw: String = adapter.get_value(value).unwrap_or_default();
        for server in split_dns_servers(&raw) {
            if !servers.contains(&server) {
                servers.push(server);
            }
        }
    }
    Some(servers)
}

#[cfg(windows)]
fn qos_covers_every_network() -> bool {
    RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(QOS_SCOPE_PATH, KEY_READ)
        .is_ok_and(|key| {
            // Windows documents text, but some guides have people create a number.
            key.get_value::<String, _>(QOS_SCOPE_VALUE)
                .is_ok_and(|value| value.trim() == QOS_EVERY_NETWORK)
                || key
                    .get_value::<u32, _>(QOS_SCOPE_VALUE)
                    .is_ok_and(|value| value == 1)
        })
}

/// Whether QoS was switched on after Windows last started.
pub fn qos_waits_for_restart(store: &RollbackStore) -> bool {
    let started_at = i64::try_from(sysinfo::System::boot_time()).unwrap_or(0);
    store.list_active().is_ok_and(|entries| {
        entries.iter().any(|entry| {
            entry.category == "network_qos_scope" && entry.created_at_unix > started_at
        })
    })
}

/// Returns settings to the values they had before ZapBoost changed them.
fn undo_recorded(store: &RollbackStore, categories: &[&str]) -> AppResult<()> {
    for entry in store.list_active()? {
        if categories.contains(&entry.category.as_str()) {
            crate::undo::restore_entry(&entry)?;
            store.mark_restored(entry.id)?;
        }
    }
    Ok(())
}

#[cfg(windows)]
pub fn read_network_tweaks_status() -> NetworkTweaksStatus {
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let has_qos_rules = hklm
        .open_subkey_with_flags(format!(r"{QOS_ROOT_PATH}\{QOS_POLICY_VALORANT}"), KEY_READ)
        .is_ok()
        && hklm
            .open_subkey_with_flags(format!(r"{QOS_ROOT_PATH}\{QOS_POLICY_LEAGUE}"), KEY_READ)
            .is_ok()
        && hklm
            .open_subkey_with_flags(format!(r"{QOS_ROOT_PATH}\{QOS_POLICY_TFT}"), KEY_READ)
            .is_ok();

    let throttling_disabled = hklm
        .open_subkey_with_flags(MULTIMEDIA_PROFILE_PATH, KEY_READ)
        .and_then(|k| k.get_value::<u32, _>("NetworkThrottlingIndex"))
        .is_ok_and(|v| v == 0xFFFF_FFFF);

    let mut tcp_nodelay_interfaces = 0usize;
    if let Ok(root) = hklm.open_subkey_with_flags(TCPIP_INTERFACES_PATH, KEY_READ) {
        for sub_name in root.enum_keys().flatten() {
            if !is_braced_uuid(&sub_name) {
                continue;
            }
            if let Ok(if_key) = root.open_subkey_with_flags(&sub_name, KEY_READ) {
                if !interface_has_active_ipv4(&if_key) {
                    continue;
                }
                let nodelay = if_key.get_value::<u32, _>("TCPNoDelay").unwrap_or(0);
                let ack = if_key.get_value::<u32, _>("TcpAckFrequency").unwrap_or(0);
                if nodelay == 1 && ack == 1 {
                    tcp_nodelay_interfaces += 1;
                }
            }
        }
    }

    let adapters = Adapters::read();
    let (active_dns, custom_dns) = match read_static_dns(&adapters) {
        None => (None, None),
        Some(servers) => match classify_dns(&servers) {
            Some(preset) => (Some(preset), None),
            None => (None, Some(servers.join(", "))),
        },
    };

    let covers_every_network = qos_covers_every_network();
    NetworkTweaksStatus {
        qos_enabled: has_qos_rules && covers_every_network,
        qos_partial: has_qos_rules && !covers_every_network,
        // Only the undo history knows; the caller fills it in.
        qos_needs_restart: false,
        throttling_disabled,
        tcp_nodelay_interfaces,
        active_dns,
        custom_dns,
        vpn_in_use: adapters.vpn_in_use(),
    }
}

#[cfg(not(windows))]
pub fn read_network_tweaks_status() -> NetworkTweaksStatus {
    NetworkTweaksStatus::default()
}

#[cfg(windows)]
fn write_single_qos_policy(qos_root: &RegKey, policy_name: &str, exe_name: &str) -> AppResult<()> {
    let (key, _) = qos_root.create_subkey(policy_name)?;
    key.set_value("Version", &"1.0")?;
    key.set_value("Application Name", &exe_name)?;
    key.set_value("Protocol", &"*")?;
    key.set_value("Local Port", &"*")?;
    key.set_value("Local IP", &"*")?;
    key.set_value("Local IP Prefix Length", &"*")?;
    key.set_value("Remote Port", &"*")?;
    key.set_value("Remote IP", &"*")?;
    key.set_value("Remote IP Prefix Length", &"*")?;
    key.set_value("DSCP Value", &"46")?;
    key.set_value("Throttle Rate", &"-1")?;
    Ok(())
}

/// Applies or removes Windows Policy-based QoS (DSCP 46) for Valorant and League/TFT.
/// Requires Administrator privileges and records a rollback snapshot.
#[cfg(windows)]
pub fn set_game_qos_policy(enabled: bool, store: &RollbackStore) -> AppResult<ActionResult> {
    if !is_elevated() {
        return Err(AppError::ElevationRequired);
    }

    if enabled {
        let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
        let (qos_root, _) = hklm.create_subkey(QOS_ROOT_PATH)?;
        write_single_qos_policy(
            &qos_root,
            QOS_POLICY_VALORANT,
            crate::models::GameId::Valorant.process_name(),
        )?;
        write_single_qos_policy(
            &qos_root,
            QOS_POLICY_LEAGUE,
            crate::models::GameId::LeagueOfLegends.process_name(),
        )?;
        write_single_qos_policy(
            &qos_root,
            QOS_POLICY_TFT,
            crate::models::GameId::TeamfightTactics.process_name(),
        )?;
        let snapshot = store.record_snapshot("network_qos", "riot_dscp_46", "absent", "enabled")?;
        if !qos_covers_every_network() {
            let (scope, _) = hklm.create_subkey(QOS_SCOPE_PATH)?;
            let previous = scope
                .get_value::<String, _>(QOS_SCOPE_VALUE)
                .unwrap_or_else(|_| MISSING.into());
            store.record_snapshot(
                "network_qos_scope",
                QOS_SCOPE_VALUE,
                &previous,
                QOS_EVERY_NETWORK,
            )?;
            scope.set_value(QOS_SCOPE_VALUE, &QOS_EVERY_NETWORK)?;
        }
        Ok(ActionResult {
            ok: true,
            message: if qos_waits_for_restart(store) {
                "Đã bật ưu tiên gói tin cho Valorant, TFT & LoL. Khởi động lại máy để có hiệu lực."
                    .into()
            } else {
                "Đã bật ưu tiên gói tin cho Valorant, TFT & LoL.".into()
            },
            bytes_freed: None,
            files_removed: None,
            backup_id: Some(snapshot.id),
        })
    } else {
        undo_recorded(store, &["network_qos", "network_qos_scope"])?;
        // Rules from a version that kept no record.
        remove_game_qos_policy_raw()?;
        let _ = store.log_event("QOS_REMOVED", "Removed ZapBoost DSCP 46 policies");
        Ok(ActionResult {
            ok: true,
            message: "Đã gỡ Policy-based QoS (DSCP 46) cho game Riot.".into(),
            bytes_freed: None,
            files_removed: None,
            backup_id: None,
        })
    }
}

#[cfg(not(windows))]
pub fn set_game_qos_policy(_enabled: bool, _store: &RollbackStore) -> AppResult<ActionResult> {
    Err(AppError::UnsupportedPlatform)
}

#[cfg(windows)]
pub fn remove_game_qos_policy_raw() -> AppResult<()> {
    if !is_elevated() {
        return Err(AppError::ElevationRequired);
    }
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let Ok(qos_root) = hklm.open_subkey_with_flags(QOS_ROOT_PATH, KEY_WRITE) else {
        return Ok(());
    };
    for name in [QOS_POLICY_VALORANT, QOS_POLICY_LEAGUE, QOS_POLICY_TFT] {
        if let Err(err) = qos_root.delete_subkey_all(name) {
            if err.kind() != std::io::ErrorKind::NotFound {
                return Err(AppError::Io(err.kind().to_string()));
            }
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn remove_game_qos_policy_raw() -> AppResult<()> {
    Err(AppError::UnsupportedPlatform)
}

#[cfg(windows)]
pub fn restore_qos_scope_raw(previous: &str) -> AppResult<()> {
    if !is_elevated() {
        return Err(AppError::ElevationRequired);
    }
    let Ok(scope) = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(QOS_SCOPE_PATH, KEY_READ | KEY_WRITE)
    else {
        return Ok(());
    };
    if previous == MISSING {
        if let Err(err) = scope.delete_value(QOS_SCOPE_VALUE) {
            if err.kind() != std::io::ErrorKind::NotFound {
                return Err(AppError::Io(err.kind().to_string()));
            }
        }
    } else {
        scope.set_value(QOS_SCOPE_VALUE, &previous)?;
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn restore_qos_scope_raw(_previous: &str) -> AppResult<()> {
    Err(AppError::UnsupportedPlatform)
}

/// Applies or reverts `NetworkThrottlingIndex` and per-interface `TCPNoDelay`/`TcpAckFrequency`.
/// Requires Administrator privileges and snapshots every modified key for exact rollback.
#[cfg(windows)]
pub fn set_network_low_latency_tweaks(
    enabled: bool,
    store: &RollbackStore,
) -> AppResult<ActionResult> {
    if !is_elevated() {
        return Err(AppError::ElevationRequired);
    }

    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let (mm_key, _) = hklm.create_subkey(MULTIMEDIA_PROFILE_PATH)?;
    let prev_throttle = mm_key
        .get_value::<u32, _>("NetworkThrottlingIndex")
        .map(|v| v.to_string())
        .unwrap_or_else(|_| MISSING.into());
    let next_throttle: u32 = if enabled { 0xFFFF_FFFF } else { 10 };
    let last_backup_id = if enabled {
        let snapshot = store.record_snapshot(
            "network_throttling",
            "NetworkThrottlingIndex",
            &prev_throttle,
            &next_throttle.to_string(),
        )?;
        Some(snapshot.id)
    } else {
        None
    };
    mm_key.set_value("NetworkThrottlingIndex", &next_throttle)?;

    let mut updated_ifaces = 0usize;
    if let Ok(root) = hklm.open_subkey_with_flags(TCPIP_INTERFACES_PATH, KEY_READ | KEY_WRITE) {
        let keys: Vec<String> = root.enum_keys().flatten().collect();
        for sub_name in keys {
            if !is_braced_uuid(&sub_name) {
                continue;
            }
            let Ok(if_key) = root.open_subkey_with_flags(&sub_name, KEY_READ | KEY_WRITE) else {
                continue;
            };
            if !interface_has_active_ipv4(&if_key) {
                continue;
            }
            if enabled {
                let prev_nodelay = if_key
                    .get_value::<u32, _>("TCPNoDelay")
                    .map(|v| v.to_string())
                    .unwrap_or_else(|_| MISSING.into());
                let prev_ack = if_key
                    .get_value::<u32, _>("TcpAckFrequency")
                    .map(|v| v.to_string())
                    .unwrap_or_else(|_| MISSING.into());
                let _ = store.record_snapshot(
                    "network_tcp",
                    &sub_name,
                    &format!("{prev_nodelay},{prev_ack}"),
                    "1,1",
                )?;
                let one: u32 = 1;
                if_key.set_value("TCPNoDelay", &one)?;
                if_key.set_value("TcpAckFrequency", &one)?;
            } else {
                let _ = if_key.delete_value("TCPNoDelay");
                let _ = if_key.delete_value("TcpAckFrequency");
            }
            updated_ifaces += 1;
        }
    }
    if !enabled {
        // Windows' defaults are in place now; values the player had before take precedence.
        undo_recorded(store, &["network_throttling", "network_tcp"])?;
    }

    Ok(ActionResult {
        ok: true,
        message: if enabled {
            format!(
                "Đã tắt Network Throttling & bật TCPNoDelay/TcpAckFrequency trên {updated_ifaces} card mạng."
            )
        } else {
            format!(
                "Đã khôi phục Network Throttling & gỡ TCPNoDelay trên {updated_ifaces} card mạng."
            )
        },
        bytes_freed: None,
        files_removed: None,
        backup_id: last_backup_id,
    })
}

#[cfg(not(windows))]
pub fn set_network_low_latency_tweaks(
    _enabled: bool,
    _store: &RollbackStore,
) -> AppResult<ActionResult> {
    Err(AppError::UnsupportedPlatform)
}

#[cfg(windows)]
pub fn restore_network_throttling_raw(prev: &str) -> AppResult<()> {
    if !is_elevated() {
        return Err(AppError::ElevationRequired);
    }
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let mm_key = hklm.open_subkey_with_flags(MULTIMEDIA_PROFILE_PATH, KEY_WRITE)?;
    if prev == MISSING {
        if let Err(err) = mm_key.delete_value("NetworkThrottlingIndex") {
            if err.kind() != std::io::ErrorKind::NotFound {
                return Err(AppError::Io(err.kind().to_string()));
            }
        }
    } else if let Ok(val) = prev.parse::<u32>() {
        mm_key.set_value("NetworkThrottlingIndex", &val)?;
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn restore_network_throttling_raw(_prev: &str) -> AppResult<()> {
    Err(AppError::UnsupportedPlatform)
}

#[cfg(windows)]
pub fn restore_tcp_interface_raw(guid: &str, prev: &str) -> AppResult<()> {
    if !is_elevated() {
        return Err(AppError::ElevationRequired);
    }
    if !is_braced_uuid(guid) {
        return Err(AppError::PolicyBlocked(
            "Invalid TCP interface GUID.".into(),
        ));
    }
    let Some((prev_nodelay, prev_ack)) = prev.split_once(',') else {
        return Err(AppError::InvalidInput("Malformed TCP snapshot.".into()));
    };
    let hklm = RegKey::predef(HKEY_LOCAL_MACHINE);
    let if_key =
        match hklm.open_subkey_with_flags(format!(r"{TCPIP_INTERFACES_PATH}\{guid}"), KEY_WRITE) {
            Ok(key) => key,
            // The network card is gone, and the change with it.
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(err) => return Err(err.into()),
        };

    for (val_name, stored) in [("TCPNoDelay", prev_nodelay), ("TcpAckFrequency", prev_ack)] {
        if stored == MISSING {
            if let Err(err) = if_key.delete_value(val_name) {
                if err.kind() != std::io::ErrorKind::NotFound {
                    return Err(AppError::Io(err.kind().to_string()));
                }
            }
        } else if let Ok(v) = stored.parse::<u32>() {
            if_key.set_value(val_name, &v)?;
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn restore_tcp_interface_raw(_guid: &str, _prev: &str) -> AppResult<()> {
    Err(AppError::UnsupportedPlatform)
}

/// Flushes the Windows DNS resolver cache using absolute-path `ipconfig.exe /flushdns`.
pub fn flush_dns(store: &RollbackStore) -> AppResult<ActionResult> {
    let output = run_system_binary(SystemBinary::IpConfig, &["/flushdns"])?;
    if !output.status.success() {
        return Err(AppError::Command("ipconfig /flushdns failed.".into()));
    }
    let _ = store.log_event("DNS_FLUSHED", "ipconfig /flushdns succeeded");
    Ok(ActionResult {
        ok: true,
        message: "Đã xóa bộ nhớ đệm DNS (Flush DNS).".into(),
        bytes_freed: None,
        files_removed: None,
        backup_id: None,
    })
}

/// Switches DNS on the PC's own connected cards. Adapters of VPNs and virtual machines keep theirs:
/// a VPN needs its own servers to find the names behind it.
pub fn apply_dns_preset(preset: DnsPreset, store: &RollbackStore) -> AppResult<ActionResult> {
    if !is_elevated() {
        return Err(AppError::ElevationRequired);
    }
    release_virtual_adapters(store);

    let adapters = Adapters::read();
    let names: Vec<&str> = adapters
        .own()
        .into_iter()
        .map(|adapter| adapter.name.as_str())
        .filter(|name| is_safe_adapter_name(name))
        .collect();
    if names.is_empty() {
        return Err(AppError::Command(
            "Không tìm thấy card mạng đang kết nối.".into(),
        ));
    }

    let servers = preset
        .servers()
        .map(|(primary, secondary)| format!("{primary},{secondary}"))
        .unwrap_or_default();
    let mut last_backup = None;
    for name in &names {
        let previous = read_adapter_dns(name).join(",");
        let snapshot = store.record_snapshot("network_dns", name, &previous, preset.label())?;
        last_backup = Some(snapshot.id);
        if let Err(err) = set_adapter_dns(name, &servers) {
            let _ = store.cancel_snapshot(&snapshot);
            return Err(err);
        }
        let _ = store.close_if_original("network_dns", name, &servers);
    }

    let mut message = format!(
        "Đã đổi DNS sang {} cho {}.",
        preset.label(),
        names.join(", ")
    );
    if adapters.vpn_in_use() {
        message.push_str(" VPN đang bật có thể dùng DNS riêng cho tới khi bạn tắt.");
    }
    Ok(ActionResult {
        ok: true,
        message,
        bytes_freed: None,
        files_removed: None,
        backup_id: last_backup,
    })
}

/// Up to v0.8.0 a DNS choice also went to the adapters of VPNs and virtual machines. Gives those
/// their own servers back wherever that choice is still in place.
pub fn release_virtual_adapters(store: &RollbackStore) {
    let adapters = Adapters::read();
    for entry in store.list_active().unwrap_or_default() {
        let name = entry.tweak_key.as_str();
        if entry.category == "network_dns"
            && adapters.is_virtual(name)
            && is_still_set(&read_adapter_dns(name), &entry.applied_value)
            && restore_adapter_dns(name, &entry.previous_value).is_ok()
        {
            let _ = store.mark_restored(entry.id);
        }
    }
}

/// Adapter GUID for a connection name such as "Wi-Fi".
#[cfg(windows)]
fn adapter_guid(adapter: &str) -> Option<String> {
    let root = RegKey::predef(HKEY_LOCAL_MACHINE)
        .open_subkey_with_flags(NETWORK_CONNECTIONS_PATH, KEY_READ)
        .ok()?;
    root.enum_keys().flatten().find(|guid| {
        is_braced_uuid(guid)
            && root
                .open_subkey_with_flags(format!(r"{guid}\Connection"), KEY_READ)
                .and_then(|key| key.get_value::<String, _>("Name"))
                .is_ok_and(|name| name == adapter)
    })
}

/// Manually set IPv4 DNS servers of an adapter; empty when DHCP supplies them.
#[cfg(windows)]
fn read_adapter_dns(adapter: &str) -> Vec<String> {
    adapter_guid(adapter)
        .and_then(|guid| {
            RegKey::predef(HKEY_LOCAL_MACHINE)
                .open_subkey_with_flags(format!(r"{TCPIP_INTERFACES_PATH}\{guid}"), KEY_READ)
                .ok()
        })
        .and_then(|key| key.get_value::<String, _>("NameServer").ok())
        .map(|raw| valid_ipv4_list(&raw))
        .unwrap_or_default()
}

#[cfg(not(windows))]
fn read_adapter_dns(_adapter: &str) -> Vec<String> {
    Vec::new()
}

/// Keeps only real IPv4 addresses, so stored text can never reach `netsh` as anything else.
fn valid_ipv4_list(raw: &str) -> Vec<String> {
    split_dns_servers(raw)
        .into_iter()
        .filter(|server| server.parse::<std::net::Ipv4Addr>().is_ok())
        .collect()
}

fn set_static_dns(adapter: &str, servers: &[String]) -> AppResult<()> {
    let name_arg = format!("name={adapter}");
    for (idx, server) in servers.iter().enumerate() {
        let address = format!("address={server}");
        let index = format!("index={}", idx + 1);
        let args: Vec<&str> = if idx == 0 {
            vec![
                "interface",
                "ipv4",
                "set",
                "dnsservers",
                &name_arg,
                "source=static",
                &address,
                "register=primary",
                "validate=no",
            ]
        } else {
            vec![
                "interface",
                "ipv4",
                "add",
                "dnsservers",
                &name_arg,
                &address,
                &index,
                "validate=no",
            ]
        };
        let out = run_system_binary(SystemBinary::NetSh, &args)?;
        // Only the first server is essential; a missing backup server still leaves DNS working.
        if idx == 0 && !out.status.success() {
            return Err(AppError::Command(format!(
                "Không đặt được DNS cho card mạng '{adapter}'."
            )));
        }
    }
    Ok(())
}

/// Puts back the DNS an adapter had before ZapBoost changed it. Snapshots from versions that
/// did not store the old servers fall back to DHCP.
pub fn restore_adapter_dns(adapter: &str, previous: &str) -> AppResult<()> {
    // VPNs often remove their adapter when they disconnect, and the change goes with it.
    #[cfg(windows)]
    if adapter_guid(adapter).is_none() {
        return Ok(());
    }
    set_adapter_dns(adapter, previous)
}

/// Sets an adapter's DNS servers, separated by commas. None at all leaves the choice to DHCP.
fn set_adapter_dns(adapter: &str, servers: &str) -> AppResult<()> {
    if !is_elevated() {
        return Err(AppError::ElevationRequired);
    }
    if !is_safe_adapter_name(adapter) {
        return Err(AppError::PolicyBlocked("Invalid adapter name.".into()));
    }
    let servers = valid_ipv4_list(servers);
    if !servers.is_empty() {
        return set_static_dns(adapter, &servers);
    }
    let name_arg = format!("name={adapter}");
    let out = run_system_binary(
        SystemBinary::NetSh,
        &[
            "interface",
            "ipv4",
            "set",
            "dnsservers",
            &name_arg,
            "source=dhcp",
        ],
    )?;
    if !out.status.success() {
        return Err(AppError::Command(format!(
            "Không đặt lại được DNS cho card mạng '{adapter}'."
        )));
    }
    Ok(())
}

pub fn network_preview_changes() -> Vec<PreviewChange> {
    vec![
        PreviewChange {
            category: "DNS".into(),
            target: "ipconfig.exe /flushdns".into(),
            action: "Làm mới DNS cache để tránh lỗi phân giải cũ".into(),
            requires_admin: false,
            vanguard_safe: true,
            reversible: true,
        },
        PreviewChange {
            category: "DNS".into(),
            target: "netsh.exe interface ipv4 set dnsservers (enum allow-listed)".into(),
            action: "Đổi sang DNS nhanh hơn (Cloudflare / Google / Quad9 / DHCP)".into(),
            requires_admin: true,
            vanguard_safe: true,
            reversible: true,
        },
        PreviewChange {
            category: "QoS".into(),
            target: r#"HKLM\SOFTWARE\Policies\Microsoft\Windows\QoS & Tcpip\QoS "Do not use NLA" = 1"#
                .into(),
            action: "Ưu tiên gói tin DSCP 46 cho Valorant, TFT & LoL trên mọi mạng, có hiệu lực sau khi khởi động lại máy"
                .into(),
            requires_admin: true,
            vanguard_safe: true,
            reversible: true,
        },
        PreviewChange {
            category: "TCP Low-Latency".into(),
            target: r"NetworkThrottlingIndex = 0xFFFFFFFF & TCPNoDelay / TcpAckFrequency = 1"
                .into(),
            action: "Tắt giới hạn băng thông đa phương tiện Windows và giảm trễ gửi gói TCP nhỏ"
                .into(),
            requires_admin: true,
            vanguard_safe: true,
            reversible: true,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn restores_only_valid_addresses() {
        assert_eq!(
            valid_ipv4_list("10.0.0.2, 8.8.8.8"),
            ["10.0.0.2", "8.8.8.8"]
        );
        assert!(valid_ipv4_list("").is_empty());
        assert!(valid_ipv4_list("dhcp_or_previous").is_empty());
        assert_eq!(valid_ipv4_list("1.1.1.1 & calc,::1"), ["1.1.1.1"]);
    }

    #[test]
    fn takes_back_only_its_own_dns_choice() {
        let still_set =
            |raw: &str, applied: DnsPreset| is_still_set(&split_dns_servers(raw), applied.label());
        assert!(still_set("1.1.1.1,1.0.0.1", DnsPreset::Cloudflare));
        assert!(still_set("", DnsPreset::Dhcp));
        assert!(
            !still_set("10.2.0.1", DnsPreset::Cloudflare),
            "the VPN's own"
        );
        assert!(!still_set("8.8.8.8,8.8.4.4", DnsPreset::Cloudflare));
        assert!(!still_set("", DnsPreset::Cloudflare));
    }

    #[cfg(windows)]
    #[test]
    fn a_change_is_undone_once_its_adapter_is_gone() {
        assert!(restore_adapter_dns("ZapBoost test: no such adapter", "").is_ok());
    }

    #[test]
    fn classifies_only_known_dns_server_sets() {
        let classify = |raw: &str| classify_dns(&split_dns_servers(raw));
        assert_eq!(classify(""), Some(DnsPreset::Dhcp));
        assert_eq!(classify("1.1.1.1,1.0.0.1"), Some(DnsPreset::Cloudflare));
        assert_eq!(classify("8.8.8.8 8.8.4.4"), Some(DnsPreset::Google));
        assert_eq!(classify("9.9.9.9"), Some(DnsPreset::Quad9));
        assert_eq!(
            classify("208.67.222.222,208.67.220.220"),
            Some(DnsPreset::OpenDns)
        );
        assert_eq!(classify("192.168.1.10"), None);
        assert_eq!(classify("1.1.1.1,8.8.8.8"), None);
    }
}
