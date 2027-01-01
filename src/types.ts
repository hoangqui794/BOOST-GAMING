export type GameId = 'valorant' | 'league_of_legends' | 'teamfight_tactics';
export type DnsPreset = 'dhcp' | 'cloudflare' | 'google' | 'quad9' | 'open_dns';
export type PowerPlanMode = 'balanced' | 'high_performance' | 'power_saver';
export type GraphicsPreset = 'ultra_low' | 'competitive_fps' | 'balanced' | 'quality';

export interface DetectedGame {
  /** Null for games outside Riot's. */
  id: GameId | null;
  name: string;
  processName: string;
  pid: number;
  memoryMb: number;
  cpuPercent: number;
}

export interface ProcessSummary {
  pid: number;
  name: string;
  processCount: number;
  memoryMb: number;
  cpuPercent: number;
  protected: boolean;
  gpuAccelHint: boolean;
}

export interface RamCleanResult {
  freedMb: number;
  beforeUsedMb: number;
  afterUsedMb: number;
  trimmedProcesses: number;
  timestampUnix: number;
}

export interface MemoryBreakdown {
  physicalTotalMb: number;
  physicalUsedMb: number;
  physicalAvailableMb: number;
  physicalUsagePercent: number;
  commitTotalMb: number;
  commitLimitMb: number;
  commitAvailableMb: number;
  commitUsagePercent: number;
  standbyCacheMb: number;
}

export type SafeServiceId =
  | 'w_search'
  | 'sys_main'
  | 'diag_track'
  | 'bits'
  | 'spooler'
  | 'wer_svc'
  | 'maps_broker';

export interface SafeServiceInfo {
  id: SafeServiceId;
  serviceName: string;
  displayName: string;
  description: string;
  status: string;
  autoPauseRecommended: boolean;
}

export interface AutomationSettings {
  autoBoostEnabled: boolean;
  autoRamCleanEnabled: boolean;
  ramThresholdPercent: number;
  ramCooldownSecs: number;
  autoHideOnGame: boolean;
  inGameSmartCooldown: boolean;
  autoPauseServicesOnGame: boolean;
}

export interface AutomationStatus {
  settings: AutomationSettings;
  autoBoostActive: boolean;
  activeBoostGame: string | null;
  lastRamCleanUnix: number | null;
  lastRamFreedMb: number;
  totalAutoRamCleans: number;
}

export interface NetworkTweaksStatus {
  qosEnabled: boolean;
  /** The rules exist, but Windows would apply them only on a company network. */
  qosPartial: boolean;
  /** Switched on since Windows last started, so it is not in effect yet. */
  qosNeedsRestart: boolean;
  throttlingDisabled: boolean;
  tcpNodelayInterfaces: number;
  /** Read from the PC's own network card; null when offline or when customDns is set. */
  activeDns: DnsPreset | null;
  /** Manually set servers that match no preset. */
  customDns: string | null;
  /** Internet traffic goes through a VPN, which may use DNS servers of its own. */
  vpnInUse: boolean;
}

export interface LivePingPoint {
  timestampUnix: number;
  rttMs: number | null;
}

export interface SystemMetrics {
  cpuUsagePercent: number;
  totalMemoryMb: number;
  usedMemoryMb: number;
  memoryUsagePercent: number;
  memoryBreakdown: MemoryBreakdown;
  activePowerPlan: string | null;
  gameModeEnabled: boolean | null;
  hagsEnabled: boolean | null;
  transparencyEnabled: boolean | null;
  isElevated: boolean;
  activeGames: DetectedGame[];
  backgroundHogs: ProcessSummary[];
  automation: AutomationStatus;
}

export interface PingBenchmarkResult {
  id: DnsPreset;
  label: string;
  targetIp: string;
  /** Median time to answer a lookup. */
  latencyMs: number | null;
  jitterMs: number | null;
  packetLossPercent: number;
}

export interface AutoDnsStatus {
  enabled: boolean;
  lastCheckedUnix: number | null;
  /** What the last check found and did. */
  message: string | null;
}

export interface GpuInfo {
  name: string;
  driverVersion: string;
  vendor: string;
  refreshRateHz: number | null;
  maxRefreshRateHz: number | null;
  resolution: string | null;
}

export interface GraphicsOverview {
  gpus: GpuInfo[];
  gameModeEnabled: boolean | null;
  hagsEnabled: boolean | null;
  transparencyEnabled: boolean | null;
  valorantConfigFound: boolean;
  leagueConfigFound: boolean;
  tftConfigFound: boolean;
  valorantExeFound: boolean;
  leagueExeFound: boolean;
  tftExeFound: boolean;
  valorantGpuHighPerf: boolean;
  leagueGpuHighPerf: boolean;
  tftGpuHighPerf: boolean;
  /** Read back from the game's config file; null when it matches no preset. */
  valorantPreset: GraphicsPreset | null;
  leaguePreset: GraphicsPreset | null;
  tftPreset: GraphicsPreset | null;
  /** FPS limit saved by TFT; 0 means unlimited. */
  tftFpsCap: number | null;
  /** Set when that limit wastes a faster display: the value the app would raise it to. */
  tftFpsCapTarget: number | null;
}

export interface RollbackEntry {
  id: number;
  category: string;
  tweakKey: string;
  previousValue: string;
  appliedValue: string;
  createdAtUnix: number;
  active: boolean;
}

export interface PreviewChange {
  category: string;
  target: string;
  action: string;
  requiresAdmin: boolean;
  vanguardSafe: boolean;
  reversible: boolean;
}

export interface ActionResult {
  ok: boolean;
  message: string;
  bytesFreed: number | null;
  filesRemoved: number | null;
  backupId: number | null;
}

export type CleanupTarget =
  | 'user_temp'
  | 'windows_temp'
  | 'recycle_bin'
  | 'crash_dumps'
  | 'riot_logs'
  | 'shader_cache';

export interface JunkCategoryReport {
  id: CleanupTarget;
  label: string;
  description: string;
  bytes: number;
  fileCount: number;
  recommendedDefault: boolean;
  requiresGameClosed: boolean;
  warning: string | null;
}

export interface CleanupSummary {
  totalBytesFreed: number;
  totalFilesRemoved: number;
  categoriesCleaned: CleanupTarget[];
  message: string;
}

export interface StartupAppEntry {
  name: string;
  command: string;
  scope: string;
  heavyHint: boolean;
}

export interface IpcError {
  code: string;
  message: string;
}

export interface InstalledGame {
  name: string;
  source: 'riot' | 'steam' | 'epic' | 'windows';
  /** Set only for games the app can tune. */
  riotId: GameId | null;
  installDir: string;
  /** Whether playing it triggers Auto-Boost. */
  boost: boolean;
}

export interface GameScan {
  games: InstalledGame[];
  /** True the first time the app ever looks, right after it was installed. */
  firstScan: boolean;
  /** Names that were not there at the previous scan. */
  newGames: string[];
}

/** Work that Windows only allows for administrators; survives a restart with those rights. */
export type AdminAction =
  | { kind: 'dns'; preset: DnsPreset }
  | { kind: 'qos'; enabled: boolean }
  | { kind: 'low_latency'; enabled: boolean }
  | { kind: 'service'; id: SafeServiceId; running: boolean }
  | { kind: 'restore_all' }
  | { kind: 'auto_dns' };

export type Bottleneck =
  | 'ram'
  | 'heat'
  | 'fps_cap'
  | 'gpu_power'
  | 'gpu'
  | 'cpu'
  | 'cpu_thread'
  | 'none';

export interface GpuSample {
  usagePercent: number | null;
  temperatureC: number | null;
  powerW: number | null;
  powerLimitW: number | null;
  powerMaxW: number | null;
  powerLimited: boolean;
  heatLimited: boolean;
}

/** One play session. GPU fields are null without a reading; heat and power come from NVIDIA only. */
export interface PerfSession {
  id: number;
  game: string;
  startedAtUnix: number;
  durationSecs: number;
  cpuAvg: number;
  /** The game's busiest thread, in percent of one CPU core. */
  cpuThreadAvg: number | null;
  ramFreeMinMb: number;
  gpuAvg: number | null;
  gpuTempMax: number | null;
  gpuPowerLimitW: number | null;
  gpuPowerMaxW: number | null;
  powerLimitedShare: number;
  heatLimitedShare: number;
  fpsCap: number | null;
  fpsCapLow: boolean;
  /** Measured frame rate; null when measuring was off or the game reports no frames. */
  fpsAvg: number | null;
  /** The frame rate that 99% of frames reach or beat. */
  fpsLow: number | null;
  /** Typed in by the player when nothing was measured. */
  fpsSeen: number | null;
  bottleneck: Bottleneck;
}

export interface FpsStatus {
  enabled: boolean;
  /** Riot's games run under Vanguard, so measuring them is a separate choice. */
  riotGames: boolean;
  measuring: boolean;
  problem: 'needs_admin' | 'failed' | null;
}

export interface PerfReport {
  live: PerfSession | null;
  liveGpu: GpuSample | null;
  liveCpuPercent: number | null;
  liveCpuThreadPercent: number | null;
  liveRamFreeMb: number | null;
  liveFps: number | null;
  fps: FpsStatus;
  sessions: PerfSession[];
}

export type NavTab =
  | 'overview'
  | 'performance'
  | 'network'
  | 'graphics'
  | 'optimizer'
  | 'security';
export type OptimizerView = 'auto' | 'cleaner' | 'startup' | 'services' | 'commands';

/** How many CPU/RAM samples the overview chart keeps (one every 5 s while visible). */
export const HISTORY_SLOTS = 60;

export interface MetricSample {
  cpu: number;
  ram: number;
}
