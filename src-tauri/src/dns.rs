//! Measures DNS servers with real lookups and, if the player wants, keeps the fastest one in use.

use std::net::{Ipv4Addr, SocketAddrV4, UdpSocket};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use crate::error::{AppError, AppResult};
use crate::models::{ActionResult, AutoDnsStatus, DnsPreset, PingBenchmarkResult};
use crate::network;
use crate::rollback::RollbackStore;
use crate::security::is_elevated;

const KEY_AUTO_DNS: &str = "auto_dns_enabled";
const QUERY_TIMEOUT: Duration = Duration::from_millis(800);
const ROUNDS: usize = 8;
/// Popular names every resolver has at hand, so this compares servers rather than cache luck.
const TEST_NAMES: [&str; ROUNDS] = [
    "riotgames.com",
    "steampowered.com",
    "google.com",
    "youtube.com",
    "facebook.com",
    "cloudflare.com",
    "microsoft.com",
    "epicgames.com",
];

/// Smaller gains are within normal fluctuation and not worth changing a system setting for.
const MIN_GAIN_MS: f64 = 10.0;
const MIN_GAIN_SHARE: f64 = 0.2;
const MAX_LOSS_PERCENT: f64 = 20.0;

const FIRST_CHECK_DELAY: Duration = Duration::from_secs(60);
const POLL_INTERVAL: Duration = Duration::from_secs(60);
const RECHECK_SECS: i64 = 6 * 60 * 60;
/// Slower than this is noticeable when opening pages or signing in.
const SLOW_MS: f64 = 100.0;
/// When every server is slow, do not measure them all again each minute.
const STRUGGLE_COOLDOWN_SECS: i64 = 10 * 60;

fn build_query(id: u16, name: &str) -> Vec<u8> {
    let mut packet = Vec::with_capacity(name.len() + 18);
    packet.extend(id.to_be_bytes());
    // Recursion desired, one question, no other records.
    packet.extend([0x01, 0x00, 0, 1, 0, 0, 0, 0, 0, 0]);
    for part in name.split('.') {
        packet.push(part.len() as u8);
        packet.extend(part.as_bytes());
    }
    // End of name, type A, class IN.
    packet.extend([0, 0, 1, 0, 1]);
    packet
}

fn is_answer(packet: &[u8], id: u16) -> bool {
    const NO_ERROR: u8 = 0;
    packet.len() >= 12
        && packet[..2] == id.to_be_bytes()
        && packet[2] & 0x80 != 0
        && packet[3] & 0x0F == NO_ERROR
}

/// Time in milliseconds until `server` answers a lookup of `name`.
fn time_lookup(server: Ipv4Addr, name: &str) -> Option<f64> {
    let id = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(1, |now| (now.subsec_nanos() >> 7) as u16);
    let socket = UdpSocket::bind("0.0.0.0:0").ok()?;
    socket.connect(SocketAddrV4::new(server, 53)).ok()?;
    let start = Instant::now();
    socket.send(&build_query(id, name)).ok()?;
    let mut buffer = [0u8; 1500];
    loop {
        let left = QUERY_TIMEOUT.checked_sub(start.elapsed())?;
        if left.is_zero() {
            return None;
        }
        socket.set_read_timeout(Some(left)).ok()?;
        let length = socket.recv(&mut buffer).ok()?;
        if is_answer(&buffer[..length], id) {
            return Some(start.elapsed().as_secs_f64() * 1000.0);
        }
    }
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// The median ignores the odd slow reply that would distort an average.
fn median(values: &[f64]) -> Option<f64> {
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let middle = sorted.len() / 2;
    match sorted.len() {
        0 => None,
        len if len % 2 == 1 => Some(sorted[middle]),
        _ => Some((sorted[middle - 1] + sorted[middle]) / 2.0),
    }
}

fn summarize(id: DnsPreset, server: Ipv4Addr, samples: &[Option<f64>]) -> PingBenchmarkResult {
    let answered: Vec<f64> = samples.iter().copied().flatten().collect();
    let jitter = answered
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .sum::<f64>()
        / answered.len().saturating_sub(1).max(1) as f64;
    let lost = samples.len() - answered.len();
    PingBenchmarkResult {
        id,
        label: id.label().to_string(),
        target_ip: server.to_string(),
        latency_ms: median(&answered).map(round2),
        jitter_ms: (!answered.is_empty()).then(|| round2(jitter)),
        packet_loss_percent: round2(lost as f64 / samples.len().max(1) as f64 * 100.0),
    }
}

/// Measures the public presets and the provider's own server, fastest first. Servers take turns,
/// so a short network hiccup affects all of them alike.
pub fn benchmark() -> Vec<PingBenchmarkResult> {
    let mut targets: Vec<(DnsPreset, Ipv4Addr)> = [
        DnsPreset::Cloudflare,
        DnsPreset::Google,
        DnsPreset::Quad9,
        DnsPreset::OpenDns,
    ]
    .into_iter()
    .filter_map(|preset| Some((preset, preset.servers()?.0.parse().ok()?)))
    .collect();
    if let Some(server) = network::provider_dns_server() {
        targets.push((DnsPreset::Dhcp, server));
    }

    let mut samples = vec![Vec::with_capacity(ROUNDS); targets.len()];
    for name in TEST_NAMES {
        for ((_, server), list) in targets.iter().zip(&mut samples) {
            list.push(time_lookup(*server, name));
        }
    }

    let mut results: Vec<_> = targets
        .iter()
        .zip(&samples)
        .map(|((id, server), list)| summarize(*id, *server, list))
        .collect();
    results.sort_by(|a, b| {
        let key = |r: &PingBenchmarkResult| r.latency_ms.unwrap_or(f64::INFINITY);
        key(a).total_cmp(&key(b))
    });
    results
}

fn usable_latency(result: &PingBenchmarkResult) -> Option<f64> {
    result
        .latency_ms
        .filter(|_| result.packet_loss_percent <= MAX_LOSS_PERCENT)
}

/// The preset worth switching to, or `None` when the current one is good enough.
fn better_choice(current: DnsPreset, results: &[PingBenchmarkResult]) -> Option<DnsPreset> {
    let (best, best_ms) = results
        .iter()
        .filter_map(|r| Some((r.id, usable_latency(r)?)))
        .min_by(|a, b| a.1.total_cmp(&b.1))?;
    if best == current {
        return None;
    }
    let Some(current_ms) = results
        .iter()
        .find(|r| r.id == current)
        .and_then(usable_latency)
    else {
        return Some(best);
    };
    let gain = current_ms - best_ms;
    (gain >= MIN_GAIN_MS && gain >= current_ms * MIN_GAIN_SHARE).then_some(best)
}

const fn short_name(preset: DnsPreset) -> &'static str {
    match preset {
        DnsPreset::Dhcp => "DNS nhà mạng",
        DnsPreset::Cloudflare => "Cloudflare",
        DnsPreset::Google => "Google DNS",
        DnsPreset::Quad9 => "Quad9",
        DnsPreset::OpenDns => "OpenDNS",
    }
}

/// E.g. "Cloudflare (34 ms)".
fn describe(preset: DnsPreset, results: &[PingBenchmarkResult]) -> String {
    let latency = results
        .iter()
        .find(|r| r.id == preset)
        .and_then(usable_latency);
    match latency {
        Some(ms) => format!("{} ({ms:.0} ms)", short_name(preset)),
        None => format!("{} (không ổn định)", short_name(preset)),
    }
}

fn keep_message(current: DnsPreset, results: &[PingBenchmarkResult]) -> String {
    match results.iter().find(|r| usable_latency(r).is_some()) {
        None => "Không máy chủ DNS nào trả lời ổn định, giữ nguyên.".into(),
        Some(best) if best.id == current => {
            format!("Đang dùng DNS nhanh nhất: {}.", describe(current, results))
        }
        Some(best) => format!(
            "Giữ {}: {} không nhanh hơn đáng kể.",
            describe(current, results),
            describe(best.id, results)
        ),
    }
}

/// Keeps the fastest DNS server in use without flipping back and forth.
#[derive(Default)]
pub struct AutoDns {
    status: Mutex<AutoDnsStatus>,
    /// One check at a time, whether started by the schedule or by the player.
    checking: Mutex<()>,
}

impl AutoDns {
    pub fn new(store: &RollbackStore) -> Self {
        let enabled = matches!(store.get_setting(KEY_AUTO_DNS), Ok(Some(v)) if v == "true");
        Self {
            status: Mutex::new(AutoDnsStatus {
                enabled,
                ..AutoDnsStatus::default()
            }),
            checking: Mutex::new(()),
        }
    }

    pub fn status(&self) -> AutoDnsStatus {
        self.status.lock().map(|s| s.clone()).unwrap_or_default()
    }

    pub fn set_enabled(&self, enabled: bool, store: &RollbackStore) -> AppResult<()> {
        store.set_setting(KEY_AUTO_DNS, &enabled.to_string())?;
        self.status.lock().map_err(|_| AppError::StateLock)?.enabled = enabled;
        Ok(())
    }

    /// Measures now and switches if another server is clearly faster.
    pub fn check(&self, store: &RollbackStore) -> AppResult<ActionResult> {
        let _guard = self.checking.lock().map_err(|_| AppError::StateLock)?;
        let outcome = Self::measure_and_switch(store);
        let message = match &outcome {
            Ok(message) => message.clone(),
            Err(err) => err.to_string(),
        };
        if let Ok(mut status) = self.status.lock() {
            status.last_checked_unix = Some(RollbackStore::now_unix());
            status.message = Some(message);
        }
        outcome.map(|message| ActionResult {
            ok: true,
            message,
            bytes_freed: None,
            files_removed: None,
            backup_id: None,
        })
    }

    fn measure_and_switch(store: &RollbackStore) -> AppResult<String> {
        let dns = network::read_network_tweaks_status();
        if dns.vpn_in_use {
            return Ok("Đang bật VPN nên giữ nguyên DNS. Tắt VPN thì sẽ đo lại.".into());
        }
        if let Some(custom) = dns.custom_dns {
            return Ok(format!("Giữ DNS bạn tự đặt ({custom})."));
        }
        let Some(current) = dns.active_dns else {
            return Ok("Chưa có mạng, sẽ thử lại sau.".into());
        };

        let results = benchmark();
        let Some(target) = better_choice(current, &results) else {
            return Ok(keep_message(current, &results));
        };
        // One measurement can catch a bad moment, so a second one has to agree.
        let second = benchmark();
        if better_choice(current, &second) != Some(target) {
            return Ok(keep_message(current, &second));
        }

        let (from, to) = (describe(current, &second), describe(target, &second));
        if !is_elevated() {
            return Ok(format!(
                "{to} nhanh hơn {from}, nhưng cần quyền Admin để đổi. Bấm Áp dụng ở bảng bên dưới."
            ));
        }
        network::apply_dns_preset(target, store)?;
        let _ = store.log_event("AUTO_DNS_SWITCHED", &format!("{from} -> {to}"));
        Ok(format!("Đã đổi từ {from} sang {to}."))
    }
}

/// Whether a few quick lookups show the DNS server in use failing or crawling.
fn is_struggling(samples: &[Option<f64>]) -> bool {
    let answered: Vec<f64> = samples.iter().copied().flatten().collect();
    answered.len() * 2 <= samples.len() || median(&answered).is_some_and(|ms| ms > SLOW_MS)
}

/// Three tiny lookups against the server in use; `false` when that cannot be determined, as with
/// a VPN that brings its own.
fn current_dns_is_struggling() -> bool {
    let dns = network::read_network_tweaks_status();
    let server = match dns.active_dns.filter(|_| !dns.vpn_in_use) {
        Some(DnsPreset::Dhcp) => network::provider_dns_server(),
        Some(preset) => preset.servers().and_then(|(ip, _)| ip.parse().ok()),
        None => None,
    };
    server.is_some_and(|server| {
        let samples: Vec<_> = TEST_NAMES[..3]
            .iter()
            .map(|name| time_lookup(server, name))
            .collect();
        is_struggling(&samples)
    })
}

/// Checks shortly after start, every few hours, after moving to another network, and when the
/// server in use keeps struggling. This also runs during games: changing DNS leaves open
/// connections alone, so a match is not interrupted.
pub fn start_auto_dns(auto: Arc<AutoDns>, store: Arc<RollbackStore>) {
    let _ = std::thread::Builder::new()
        .name("zapboost-dns".into())
        .spawn(move || {
            let mut checked_network = None;
            let mut struggling_polls = 0u32;
            network::release_virtual_adapters(&store);
            std::thread::sleep(FIRST_CHECK_DELAY);
            loop {
                let status = auto.status();
                let network = network::network_fingerprint();
                if status.enabled && network.is_some() {
                    let since_check = status
                        .last_checked_unix
                        .map_or(i64::MAX, |at| RollbackStore::now_unix() - at);
                    struggling_polls = if current_dns_is_struggling() {
                        struggling_polls + 1
                    } else {
                        0
                    };
                    let is_due = since_check >= RECHECK_SECS
                        || checked_network != network
                        || (struggling_polls >= 2 && since_check >= STRUGGLE_COOLDOWN_SECS);
                    if is_due {
                        let _ = auto.check(&store);
                        checked_network = network;
                        struggling_polls = 0;
                    }
                }
                std::thread::sleep(POLL_INTERVAL);
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn result(id: DnsPreset, latency: Option<f64>, loss: f64) -> PingBenchmarkResult {
        PingBenchmarkResult {
            id,
            label: String::new(),
            target_ip: String::new(),
            latency_ms: latency,
            jitter_ms: None,
            packet_loss_percent: loss,
        }
    }

    #[test]
    fn builds_a_standard_query_and_accepts_only_its_answer() {
        let query = build_query(0x1234, "riotgames.com");
        assert_eq!(query[..6], [0x12, 0x34, 0x01, 0x00, 0, 1]);
        assert_eq!(&query[12..], b"\x09riotgames\x03com\x00\x00\x01\x00\x01");

        let mut answer = query.clone();
        assert!(!is_answer(&answer, 0x1234), "a query is not an answer");
        answer[2] |= 0x80;
        assert!(is_answer(&answer, 0x1234));
        assert!(!is_answer(&answer, 0x9999));
        answer[3] = 0x82;
        assert!(!is_answer(&answer, 0x1234), "server failure");
        assert!(!is_answer(&[0x12, 0x34], 0x1234));
    }

    #[test]
    fn summarizes_with_the_median_and_loss() {
        let samples = [Some(30.0), Some(34.0), Some(400.0), None];
        let s = summarize(DnsPreset::Quad9, Ipv4Addr::new(9, 9, 9, 9), &samples);
        assert_eq!((s.latency_ms, s.packet_loss_percent), (Some(34.0), 25.0));
        assert_eq!(s.jitter_ms, Some(185.0));

        let none = summarize(DnsPreset::Quad9, Ipv4Addr::new(9, 9, 9, 9), &[None, None]);
        assert_eq!((none.latency_ms, none.jitter_ms), (None, None));
        assert_eq!(none.packet_loss_percent, 100.0);
        assert_eq!(median(&[4.0, 2.0]), Some(3.0));
    }

    #[test]
    fn notices_a_failing_or_crawling_server() {
        assert!(!is_struggling(&[Some(4.0), Some(5.0), Some(4.0)]));
        assert!(!is_struggling(&[Some(30.0), None, Some(35.0)]), "one lost");
        assert!(
            !is_struggling(&[Some(30.0), Some(500.0), Some(35.0)]),
            "one slow"
        );
        assert!(is_struggling(&[Some(30.0), None, None]));
        assert!(is_struggling(&[None, None, None]));
        assert!(is_struggling(&[Some(110.0), Some(130.0), Some(40.0)]));
    }

    #[test]
    fn switches_only_for_a_clear_gain() {
        use DnsPreset::{Cloudflare, Dhcp, Google, OpenDns};

        // The screenshot that prompted this: 2 ms apart is noise.
        let close = [
            result(Cloudflare, Some(48.0), 0.0),
            result(OpenDns, Some(49.9), 0.0),
        ];
        assert_eq!(better_choice(OpenDns, &close), None);
        assert!(keep_message(OpenDns, &close).starts_with("Giữ OpenDNS (50 ms)"));
        assert_eq!(better_choice(Cloudflare, &close), None);

        let clear = [
            result(Dhcp, Some(4.2), 0.0),
            result(Cloudflare, Some(34.0), 0.0),
            result(Google, Some(108.0), 0.0),
        ];
        assert_eq!(better_choice(Google, &clear), Some(Dhcp));
        assert_eq!(better_choice(Cloudflare, &clear), Some(Dhcp));
        assert_eq!(better_choice(Dhcp, &clear), None);

        // 12 ms of 100 is a gain in absolute terms only.
        let small_share = [
            result(Cloudflare, Some(88.0), 0.0),
            result(Google, Some(100.0), 0.0),
        ];
        assert_eq!(better_choice(Google, &small_share), None);

        // A fast but unreliable server is never chosen, and a dead current one is left.
        let lossy = [
            result(Dhcp, Some(4.0), 50.0),
            result(Cloudflare, Some(34.0), 0.0),
            result(Google, None, 100.0),
        ];
        assert_eq!(better_choice(Google, &lossy), Some(Cloudflare));
        assert_eq!(better_choice(Google, &[result(Google, None, 100.0)]), None);
    }
}
