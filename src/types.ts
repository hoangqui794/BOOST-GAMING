export type GameId = 'valorant' | 'league_of_legends' | 'teamfight_tactics';
export type DnsPreset = 'dhcp' | 'cloudflare' | 'google' | 'quad9' | 'open_dns';
export type PowerPlanMode = 'balanced' | 'high_performance' | 'power_saver';
export type GraphicsPreset = 'competitive_fps' | 'balanced' | 'quality';

export interface DetectedGame {
  id: GameId;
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
  throttlingDisabled: boolean;
  tcpNodelayInterfaces: number;
  /** Read from the adapter in use; null when offline or when customDns is set. */
  activeDns: DnsPreset | null;
  /** Manually set servers that match no preset. */
  customDns: string | null;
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
  avgMs: number | null;
  jitterMs: number | null;
  packetLossPercent: number;
  samplesMs: Array<number | null>;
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

export type NavTab = 'overview' | 'network' | 'graphics' | 'optimizer' | 'security';
export type OptimizerView = 'auto' | 'cleaner' | 'startup' | 'services' | 'commands';

/** How many CPU/RAM samples the overview chart keeps (one every 5 s while visible). */
export const HISTORY_SLOTS = 60;

export interface MetricSample {
  cpu: number;
  ram: number;
}
