use serde::{Deserialize, Serialize};

/// Allow-listed supported Riot titles. No arbitrary executable strings cross IPC for presets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GameId {
    Valorant,
    LeagueOfLegends,
    TeamfightTactics,
}

impl GameId {
    pub const ALL: [Self; 3] = [
        Self::Valorant,
        Self::LeagueOfLegends,
        Self::TeamfightTactics,
    ];

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Valorant => "valorant",
            Self::LeagueOfLegends => "league_of_legends",
            Self::TeamfightTactics => "teamfight_tactics",
        }
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::Valorant => "Valorant",
            Self::LeagueOfLegends => "Liên Minh Huyền Thoại",
            Self::TeamfightTactics => "Đấu Trường Chân Lý (TFT)",
        }
    }

    pub const fn process_name(self) -> &'static str {
        match self {
            Self::Valorant => "VALORANT-Win64-Shipping.exe",
            Self::LeagueOfLegends => "League of Legends.exe",
            Self::TeamfightTactics => "TFTClient-Win64-Shipping.exe",
        }
    }
}

/// Allow-listed DNS presets. Frontend never sends raw IPs to shell commands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DnsPreset {
    Dhcp,
    Cloudflare,
    Google,
    Quad9,
    OpenDns,
}

impl DnsPreset {
    pub const fn label(self) -> &'static str {
        match self {
            Self::Dhcp => "Mặc định nhà mạng (DHCP)",
            Self::Cloudflare => "Cloudflare (1.1.1.1)",
            Self::Google => "Google DNS (8.8.8.8)",
            Self::Quad9 => "Quad9 (9.9.9.9)",
            Self::OpenDns => "OpenDNS (208.67.222.222)",
        }
    }

    pub const fn servers(self) -> Option<(&'static str, &'static str)> {
        match self {
            Self::Dhcp => None,
            Self::Cloudflare => Some(("1.1.1.1", "1.0.0.1")),
            Self::Google => Some(("8.8.8.8", "8.8.4.4")),
            Self::Quad9 => Some(("9.9.9.9", "149.112.112.112")),
            Self::OpenDns => Some(("208.67.222.222", "208.67.220.220")),
        }
    }
}

/// Allow-listed Windows Power Plan modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerPlanMode {
    Balanced,
    HighPerformance,
    PowerSaver,
}

impl PowerPlanMode {
    pub const fn guid(self) -> &'static str {
        match self {
            Self::Balanced => "381b4222-f694-41f0-9685-ff5bb260df2e",
            Self::HighPerformance => "8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c",
            Self::PowerSaver => "a1841308-3541-4fab-bc81-f71556f20b4a",
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Balanced => "Balanced",
            Self::HighPerformance => "High Performance",
            Self::PowerSaver => "Power Saver",
        }
    }
}

/// Safe graphics config presets (only menu-exposed standard options).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GraphicsPreset {
    UltraLow,
    CompetitiveFps,
    Balanced,
    Quality,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MemoryBreakdown {
    pub physical_total_mb: u64,
    pub physical_used_mb: u64,
    pub physical_available_mb: u64,
    pub physical_usage_percent: f32,
    pub commit_total_mb: u64,
    pub commit_limit_mb: u64,
    pub commit_available_mb: u64,
    pub commit_usage_percent: f32,
    pub standby_cache_mb: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SafeServiceId {
    WSearch,
    SysMain,
    DiagTrack,
    Bits,
    Spooler,
    WerSvc,
    MapsBroker,
}

impl SafeServiceId {
    pub const fn all() -> &'static [Self] {
        &[
            Self::WSearch,
            Self::Bits,
            Self::DiagTrack,
            Self::SysMain,
            Self::WerSvc,
            Self::Spooler,
            Self::MapsBroker,
        ]
    }

    pub const fn service_name(self) -> &'static str {
        match self {
            Self::WSearch => "WSearch",
            Self::SysMain => "SysMain",
            Self::DiagTrack => "DiagTrack",
            Self::Bits => "BITS",
            Self::Spooler => "Spooler",
            Self::WerSvc => "WerSvc",
            Self::MapsBroker => "MapsBroker",
        }
    }

    pub fn from_service_name(name: &str) -> Option<Self> {
        let lower = name.trim().to_ascii_lowercase();
        Self::all()
            .iter()
            .copied()
            .find(|id| id.service_name().to_ascii_lowercase() == lower)
    }

    pub const fn display_name(self) -> &'static str {
        match self {
            Self::WSearch => "Windows Search Indexer",
            Self::SysMain => "SysMain (Superfetch)",
            Self::DiagTrack => "Telemetry (DiagTrack)",
            Self::Bits => "Background Intelligent Transfer",
            Self::Spooler => "Print Spooler (Máy in)",
            Self::WerSvc => "Windows Error Reporting",
            Self::MapsBroker => "Downloaded Maps Manager",
        }
    }

    pub const fn description(self) -> &'static str {
        match self {
            Self::WSearch => {
                "Đánh chỉ mục file nền — hay làm đĩa chạy 100% bất chợt khi chơi game."
            }
            Self::SysMain => "Nạp trước app vào RAM — trên ổ SSD có thể tạm dừng lúc chơi.",
            Self::DiagTrack => "Gửi dữ liệu chẩn đoán Microsoft chạy ngầm.",
            Self::Bits => {
                "Tải cập nhật Windows ngầm — dễ gây nhảy ping giữa trận (tự bật lại khi thoát)."
            }
            Self::Spooler => "Hàng đợi in ấn — tạm dừng sẽ không in được cho tới khi bật lại.",
            Self::WerSvc => "Thu thập báo cáo lỗi ứng dụng gửi Microsoft.",
            Self::MapsBroker => "Cập nhật dữ liệu bản đồ offline Windows.",
        }
    }

    pub const fn auto_pause_recommended(self) -> bool {
        matches!(
            self,
            Self::WSearch | Self::Bits | Self::DiagTrack | Self::WerSvc
        )
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SafeServiceInfo {
    pub id: SafeServiceId,
    pub service_name: String,
    pub display_name: String,
    pub description: String,
    pub status: String,
    pub auto_pause_recommended: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SystemMetrics {
    pub cpu_usage_percent: f32,
    pub total_memory_mb: u64,
    pub used_memory_mb: u64,
    pub memory_usage_percent: f32,
    pub memory_breakdown: MemoryBreakdown,
    pub active_power_plan: Option<String>,
    pub game_mode_enabled: Option<bool>,
    pub hags_enabled: Option<bool>,
    pub transparency_enabled: Option<bool>,
    pub is_elevated: bool,
    pub active_games: Vec<DetectedGame>,
    pub background_hogs: Vec<ProcessSummary>,
    pub automation: AutomationStatus,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedGame {
    /// `None` for games outside Riot's, which are recognised by their install folder.
    pub id: Option<GameId>,
    pub name: String,
    pub process_name: String,
    pub pid: u32,
    pub memory_mb: u64,
    pub cpu_percent: f32,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessSummary {
    pub pid: u32,
    pub name: String,
    pub process_count: usize,
    pub memory_mb: u64,
    pub cpu_percent: f32,
    pub protected: bool,
    pub gpu_accel_hint: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RamCleanResult {
    pub freed_mb: i64,
    pub before_used_mb: u64,
    pub after_used_mb: u64,
    pub trimmed_processes: usize,
    pub timestamp_unix: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationSettings {
    pub auto_boost_enabled: bool,
    pub auto_ram_clean_enabled: bool,
    pub ram_threshold_percent: u8,
    pub ram_cooldown_secs: u64,
    pub auto_hide_on_game: bool,
    pub in_game_smart_cooldown: bool,
    pub auto_pause_services_on_game: bool,
}

impl Default for AutomationSettings {
    fn default() -> Self {
        Self {
            auto_boost_enabled: true,
            auto_ram_clean_enabled: true,
            ram_threshold_percent: 75,
            ram_cooldown_secs: 60,
            auto_hide_on_game: false,
            in_game_smart_cooldown: true,
            auto_pause_services_on_game: false,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutomationStatus {
    pub settings: AutomationSettings,
    pub auto_boost_active: bool,
    pub active_boost_game: Option<String>,
    pub last_ram_clean_unix: Option<i64>,
    pub last_ram_freed_mb: i64,
    pub total_auto_ram_cleans: u64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NetworkTweaksStatus {
    pub qos_enabled: bool,
    /// The rules exist, but Windows would apply them only on a company network.
    pub qos_partial: bool,
    /// Switched on since Windows last started, so it is not in effect yet.
    pub qos_needs_restart: bool,
    pub throttling_disabled: bool,
    pub tcp_nodelay_interfaces: usize,
    /// Preset set on the PC's own network card that is online.
    pub active_dns: Option<DnsPreset>,
    /// Manually configured servers that match no preset.
    pub custom_dns: Option<String>,
    /// Internet traffic goes through a VPN, which may use DNS servers of its own.
    pub vpn_in_use: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LivePingPoint {
    pub timestamp_unix: i64,
    pub rtt_ms: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PingBenchmarkResult {
    pub id: DnsPreset,
    pub label: String,
    pub target_ip: String,
    /// Median time to answer a lookup.
    pub latency_ms: Option<f64>,
    pub jitter_ms: Option<f64>,
    pub packet_loss_percent: f64,
}

#[derive(Debug, Clone, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AutoDnsStatus {
    pub enabled: bool,
    pub last_checked_unix: Option<i64>,
    /// What the last check found and did, in the player's language.
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GpuInfo {
    pub name: String,
    pub driver_version: String,
    pub vendor: String,
    pub refresh_rate_hz: Option<u32>,
    pub max_refresh_rate_hz: Option<u32>,
    pub resolution: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GraphicsOverview {
    pub gpus: Vec<GpuInfo>,
    pub game_mode_enabled: Option<bool>,
    pub hags_enabled: Option<bool>,
    pub transparency_enabled: Option<bool>,
    pub valorant_config_found: bool,
    pub league_config_found: bool,
    pub tft_config_found: bool,
    pub valorant_exe_found: bool,
    pub league_exe_found: bool,
    pub tft_exe_found: bool,
    pub valorant_gpu_high_perf: bool,
    pub league_gpu_high_perf: bool,
    pub tft_gpu_high_perf: bool,
    pub valorant_preset: Option<GraphicsPreset>,
    pub league_preset: Option<GraphicsPreset>,
    pub tft_preset: Option<GraphicsPreset>,
    /// FPS limit saved by TFT; 0 means unlimited.
    pub tft_fps_cap: Option<u32>,
    /// Set when that limit wastes a faster display: the value ZapBoost would raise it to.
    pub tft_fps_cap_target: Option<u32>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RollbackEntry {
    pub id: i64,
    pub category: String,
    pub tweak_key: String,
    pub previous_value: String,
    pub applied_value: String,
    pub created_at_unix: i64,
    pub active: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PreviewChange {
    pub category: String,
    pub target: String,
    pub action: String,
    pub requires_admin: bool,
    pub vanguard_safe: bool,
    pub reversible: bool,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ActionResult {
    pub ok: bool,
    pub message: String,
    pub bytes_freed: Option<u64>,
    pub files_removed: Option<u64>,
    pub backup_id: Option<i64>,
}

/// Allow-listed cleanup targets. No raw filesystem paths cross IPC.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CleanupTarget {
    UserTemp,
    WindowsTemp,
    RecycleBin,
    CrashDumps,
    RiotLogs,
    ShaderCache,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct JunkCategoryReport {
    pub id: CleanupTarget,
    pub label: String,
    pub description: String,
    pub bytes: u64,
    pub file_count: u64,
    pub recommended_default: bool,
    pub requires_game_closed: bool,
    pub warning: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CleanupSummary {
    pub total_bytes_freed: u64,
    pub total_files_removed: u64,
    pub categories_cleaned: Vec<CleanupTarget>,
    pub message: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StartupAppEntry {
    pub name: String,
    pub command: String,
    pub scope: String,
    pub heavy_hint: bool,
}
