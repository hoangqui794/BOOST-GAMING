import { invoke } from '@tauri-apps/api/core';
import type {
  ActionResult,
  AdminAction,
  AutoDnsStatus,
  AutomationSettings,
  AutomationStatus,
  CleanupSummary,
  CleanupTarget,
  DnsPreset,
  GameId,
  GameScan,
  GraphicsOverview,
  GraphicsPreset,
  JunkCategoryReport,
  LivePingPoint,
  NetworkTweaksStatus,
  PerfReport,
  PingBenchmarkResult,
  PowerPlanMode,
  PreviewChange,
  RamCleanResult,
  RollbackEntry,
  SafeServiceId,
  SafeServiceInfo,
  StartupAppEntry,
  SystemMetrics,
} from '../types';

declare global {
  interface Window {
    __TAURI_INTERNALS__?: unknown;
  }
}

export function isTauriRuntime(): boolean {
  return typeof window !== 'undefined' && window.__TAURI_INTERNALS__ !== undefined;
}

const DEMO_AUTOMATION: AutomationStatus = {
  settings: {
    autoBoostEnabled: true,
    autoRamCleanEnabled: true,
    ramThresholdPercent: 75,
    ramCooldownSecs: 60,
    autoHideOnGame: false,
    inGameSmartCooldown: true,
    autoPauseServicesOnGame: false,
  },
  autoBoostActive: false,
  activeBoostGame: null,
  lastRamCleanUnix: null,
  lastRamFreedMb: 0,
  totalAutoRamCleans: 0,
};

const DEMO_METRICS: SystemMetrics = {
  cpuUsagePercent: 24.5,
  totalMemoryMb: 16384,
  usedMemoryMb: 10211,
  memoryUsagePercent: 62.3,
  memoryBreakdown: {
    physicalTotalMb: 16163,
    physicalUsedMb: 10211,
    physicalAvailableMb: 5952,
    physicalUsagePercent: 63.2,
    commitTotalMb: 29549,
    commitLimitMb: 32547,
    commitAvailableMb: 2998,
    commitUsagePercent: 90.8,
    standbyCacheMb: 5432,
  },
  activePowerPlan: '381b4222-f694-41f0-9685-ff5bb260df2e',
  gameModeEnabled: true,
  hagsEnabled: true,
  transparencyEnabled: true,
  isElevated: false,
  activeGames: [],
  backgroundHogs: [
    { pid: 4120, name: 'chrome-headless-shell.exe', processCount: 25, memoryMb: 1238, cpuPercent: 5.2, protected: false, gpuAccelHint: true },
    { pid: 5112, name: 'claude.exe', processCount: 15, memoryMb: 1074, cpuPercent: 2.8, protected: false, gpuAccelHint: true },
    { pid: 6320, name: 'chrome.exe', processCount: 22, memoryMb: 766, cpuPercent: 3.1, protected: false, gpuAccelHint: true },
    { pid: 8832, name: 'Zalo.exe', processCount: 9, memoryMb: 345, cpuPercent: 0.9, protected: false, gpuAccelHint: true },
  ],
  automation: DEMO_AUTOMATION,
};

/** Browser preview only: small movement so charts and bars look alive. */
function demoMetrics(): SystemMetrics {
  const mem = DEMO_METRICS.memoryBreakdown;
  const used = Math.round(mem.physicalUsedMb + (Math.random() - 0.5) * 900);
  const percent = (used / mem.physicalTotalMb) * 100;
  return {
    ...DEMO_METRICS,
    cpuUsagePercent: 14 + Math.random() * 28,
    totalMemoryMb: mem.physicalTotalMb,
    usedMemoryMb: used,
    memoryUsagePercent: percent,
    memoryBreakdown: {
      ...mem,
      physicalUsedMb: used,
      physicalAvailableMb: mem.physicalTotalMb - used,
      physicalUsagePercent: percent,
    },
  };
}

const DEMO_DNS: PingBenchmarkResult[] = [
  { id: 'dhcp', label: 'Mặc định nhà mạng (DHCP)', targetIp: '192.168.1.1', latencyMs: 5.1, jitterMs: 0.6, packetLossPercent: 0 },
  { id: 'cloudflare', label: 'Cloudflare (1.1.1.1)', targetIp: '1.1.1.1', latencyMs: 14.2, jitterMs: 1.4, packetLossPercent: 0 },
  { id: 'quad9', label: 'Quad9 (9.9.9.9)', targetIp: '9.9.9.9', latencyMs: 32.1, jitterMs: 3.1, packetLossPercent: 0 },
  { id: 'open_dns', label: 'OpenDNS (208.67.222.222)', targetIp: '208.67.222.222', latencyMs: 41.8, jitterMs: 4.6, packetLossPercent: 0 },
  { id: 'google', label: 'Google DNS (8.8.8.8)', targetIp: '8.8.8.8', latencyMs: 81.6, jitterMs: 2.3, packetLossPercent: 0 },
];

const DEMO_TWEAKS: NetworkTweaksStatus = {
  qosEnabled: false,
  qosPartial: false,
  qosNeedsRestart: false,
  throttlingDisabled: true,
  tcpNodelayInterfaces: 0,
  activeDns: null,
  customDns: '192.168.1.10',
  vpnInUse: false,
};

const DEMO_GRAPHICS: GraphicsOverview = {
  gpus: [
    {
      name: 'NVIDIA GeForce RTX 4060 (Demo)',
      driverVersion: '32.0.15.6603',
      vendor: 'NVIDIA',
      refreshRateHz: 60,
      maxRefreshRateHz: 144,
      resolution: '1920x1080',
    },
  ],
  gameModeEnabled: true,
  hagsEnabled: true,
  transparencyEnabled: true,
  valorantConfigFound: true,
  leagueConfigFound: false,
  tftConfigFound: true,
  valorantExeFound: true,
  leagueExeFound: false,
  tftExeFound: true,
  valorantGpuHighPerf: false,
  leagueGpuHighPerf: false,
  tftGpuHighPerf: true,
  valorantPreset: null,
  leaguePreset: null,
  tftPreset: 'balanced',
  tftFpsCap: 60,
  tftFpsCapTarget: 120,
};

const DEMO_PREVIEW: PreviewChange[] = [
  {
    category: 'Power',
    target: 'powercfg.exe /setactive 8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c',
    action: 'Chuyển Power Plan sang High Performance (tự hoàn tác khi khôi phục)',
    requiresAdmin: false,
    vanguardSafe: true,
    reversible: true,
  },
  {
    category: 'DNS',
    target: 'ipconfig.exe /flushdns',
    action: 'Làm mới DNS cache để tránh lỗi phân giải cũ',
    requiresAdmin: false,
    vanguardSafe: true,
    reversible: true,
  },
  {
    category: 'QoS',
    target: 'HKLM\\SOFTWARE\\Policies\\Microsoft\\Windows\\QoS & Tcpip\\QoS "Do not use NLA" = 1',
    action: 'Ưu tiên gói tin DSCP 46 cho Valorant, TFT & LoL trên mọi mạng, có hiệu lực sau khi khởi động lại máy',
    requiresAdmin: true,
    vanguardSafe: true,
    reversible: true,
  },
  {
    category: 'TCP Low-Latency',
    target: 'NetworkThrottlingIndex = 0xFFFFFFFF & TCPNoDelay / TcpAckFrequency = 1',
    action: 'Tắt giới hạn băng thông đa phương tiện Windows và giảm trễ gửi gói TCP nhỏ',
    requiresAdmin: true,
    vanguardSafe: true,
    reversible: true,
  },
];

const DEMO_WHITELIST = [
  'vgc.exe',
  'vgtray.exe',
  'vgk.sys',
  'riotclientservices.exe',
  'valorant-win64-shipping.exe',
  'tftclient-win64-shipping.exe',
  'tftclient.exe',
  'league of legends.exe',
  'leagueclientux.exe',
  'easyanticheat*',
  'beservice*',
  'sguard64.exe',
  'msedgewebview2.exe',
  'memory compression',
  'secure system',
  'csrss.exe',
  'lsass.exe',
  'services.exe',
  'explorer.exe',
  'svchost.exe',
];

function demoNoop(actionLabel: string): ActionResult {
  return {
    ok: true,
    message: `[Demo UI] ${actionLabel} — chạy trong app desktop Tauri 2 để áp dụng thật trên Windows.`,
    bytesFreed: null,
    filesRemoved: null,
    backupId: null,
  };
}

export async function getSystemMetrics(): Promise<SystemMetrics> {
  if (!isTauriRuntime()) return demoMetrics();
  return invoke<SystemMetrics>('get_system_metrics');
}

export async function trimRamNow(): Promise<RamCleanResult> {
  if (!isTauriRuntime()) {
    return {
      freedMb: 1840,
      beforeUsedMb: 10211,
      afterUsedMb: 8371,
      trimmedProcesses: 42,
      timestampUnix: Math.floor(Date.now() / 1000),
    };
  }
  return invoke<RamCleanResult>('trim_ram_now');
}

export async function closeBackgroundApp(processName: string): Promise<ActionResult> {
  if (!isTauriRuntime()) return demoNoop(`Đã mô phỏng đóng ${processName}`);
  return invoke<ActionResult>('close_background_app', { processName });
}

export async function updateAutomationSettings(
  settings: AutomationSettings,
): Promise<AutomationStatus> {
  if (!isTauriRuntime()) return { ...DEMO_AUTOMATION, settings };
  return invoke<AutomationStatus>('update_automation_settings', { settings });
}

export async function benchmarkDnsServers(): Promise<PingBenchmarkResult[]> {
  if (!isTauriRuntime()) return DEMO_DNS;
  return invoke<PingBenchmarkResult[]>('benchmark_dns_servers');
}

const demoAutoDns: AutoDnsStatus = { enabled: false, lastCheckedUnix: null, message: null };

export async function getAutoDns(): Promise<AutoDnsStatus> {
  if (!isTauriRuntime()) return { ...demoAutoDns };
  return invoke<AutoDnsStatus>('get_auto_dns');
}

/** Turning it on also runs the first check; the result message says what it did. */
export async function setAutoDns(enabled: boolean): Promise<ActionResult> {
  if (!isTauriRuntime()) {
    await new Promise((resolve) => setTimeout(resolve, 900));
    demoAutoDns.enabled = enabled;
    if (enabled) {
      DEMO_TWEAKS.activeDns = 'dhcp';
      DEMO_TWEAKS.customDns = null;
      demoAutoDns.lastCheckedUnix = Math.floor(Date.now() / 1000);
      demoAutoDns.message = 'Đã đổi từ Google DNS (82 ms) sang DNS nhà mạng (5 ms).';
    }
    return demoNoop(enabled ? 'Đã mô phỏng tự đổi DNS' : 'Đã tắt tự đổi DNS');
  }
  return invoke<ActionResult>('set_auto_dns', { enabled });
}

export async function probeSinglePing(preset: DnsPreset): Promise<LivePingPoint> {
  if (!isTauriRuntime()) {
    const base = preset === 'google' ? 21 : preset === 'quad9' ? 31 : preset === 'open_dns' ? 40 : 14;
    return {
      timestampUnix: Math.floor(Date.now() / 1000),
      rttMs: Math.round((base + Math.random() * 6) * 10) / 10,
    };
  }
  return invoke<LivePingPoint>('probe_single_ping', { preset });
}

export async function getNetworkTweaksStatus(): Promise<NetworkTweaksStatus> {
  if (!isTauriRuntime()) {
    return { ...DEMO_TWEAKS };
  }
  return invoke<NetworkTweaksStatus>('get_network_tweaks_status');
}

export async function toggleGameQos(enabled: boolean): Promise<ActionResult> {
  if (!isTauriRuntime()) {
    await new Promise((resolve) => setTimeout(resolve, 900));
    DEMO_TWEAKS.qosEnabled = enabled;
    DEMO_TWEAKS.qosNeedsRestart = enabled;
    return demoNoop(`Đã mô phỏng QoS DSCP 46 = ${enabled ? 'ON' : 'OFF'}`);
  }
  return invoke<ActionResult>('toggle_game_qos', { enabled });
}

export async function toggleNetworkLowLatency(enabled: boolean): Promise<ActionResult> {
  if (!isTauriRuntime()) {
    await new Promise((resolve) => setTimeout(resolve, 900));
    DEMO_TWEAKS.throttlingDisabled = enabled;
    DEMO_TWEAKS.tcpNodelayInterfaces = enabled ? 1 : 0;
    return demoNoop(`Đã mô phỏng TCP Low-Latency = ${enabled ? 'ON' : 'OFF'}`);
  }
  return invoke<ActionResult>('toggle_network_low_latency', { enabled });
}

export async function flushDnsCache(): Promise<ActionResult> {
  if (!isTauriRuntime()) return demoNoop('Đã mô phỏng Flush DNS');
  return invoke<ActionResult>('flush_dns_cache');
}

export async function switchDnsPreset(preset: DnsPreset): Promise<ActionResult> {
  if (!isTauriRuntime()) {
    await new Promise((resolve) => setTimeout(resolve, 900));
    DEMO_TWEAKS.activeDns = preset;
    DEMO_TWEAKS.customDns = null;
    return demoNoop(`Đã mô phỏng đổi DNS sang ${preset}`);
  }
  return invoke<ActionResult>('switch_dns_preset', { preset });
}

export async function switchPowerPlan(mode: PowerPlanMode): Promise<ActionResult> {
  if (!isTauriRuntime()) return demoNoop(`Đã mô phỏng chuyển Power Plan sang ${mode}`);
  return invoke<ActionResult>('switch_power_plan', { mode });
}

export async function toggleGameMode(enabled: boolean): Promise<ActionResult> {
  if (!isTauriRuntime()) return demoNoop(`Đã mô phỏng Game Mode = ${enabled ? 'ON' : 'OFF'}`);
  return invoke<ActionResult>('toggle_game_mode', { enabled });
}

export async function toggleTransparency(enabled: boolean): Promise<ActionResult> {
  if (!isTauriRuntime()) return demoNoop(`Đã mô phỏng Transparency = ${enabled ? 'ON' : 'OFF'}`);
  return invoke<ActionResult>('toggle_transparency', { enabled });
}

const DEMO_JUNK_REPORTS: JunkCategoryReport[] = [
  {
    id: 'user_temp',
    label: 'File tạm người dùng (%TEMP%)',
    description: 'File tạm cũ hơn 24 giờ do ứng dụng để lại; bỏ qua file đang mở.',
    bytes: 428 * 1024 * 1024,
    fileCount: 312,
    recommendedDefault: true,
    requiresGameClosed: false,
    warning: null,
  },
  {
    id: 'windows_temp',
    label: 'File tạm Windows (C:\\Windows\\Temp)',
    description: 'File tạm hệ thống cũ hơn 24 giờ (một số file cần quyền Admin mới xóa được).',
    bytes: 96 * 1024 * 1024,
    fileCount: 41,
    recommendedDefault: true,
    requiresGameClosed: false,
    warning: null,
  },
  {
    id: 'recycle_bin',
    label: 'Thùng rác Windows (Recycle Bin)',
    description: 'Xóa toàn bộ các file đã bỏ vào Thùng rác trên các ổ đĩa.',
    bytes: 1.42 * 1024 * 1024 * 1024,
    fileCount: 19,
    recommendedDefault: false,
    requiresGameClosed: false,
    warning: 'Sẽ xóa vĩnh viễn toàn bộ file đang nằm trong Thùng rác.',
  },
  {
    id: 'crash_dumps',
    label: 'Crash Dumps & Báo lỗi Windows',
    description: 'Báo cáo lỗi ứng dụng cũ (CrashDumps / WER ReportArchive & ReportQueue).',
    bytes: 145 * 1024 * 1024,
    fileCount: 12,
    recommendedDefault: true,
    requiresGameClosed: false,
    warning: null,
  },
  {
    id: 'riot_logs',
    label: 'Nhật ký cũ Riot / Valorant / TFT / LoL',
    description: 'Log cũ từ Riot Client, Valorant, Đấu Trường Chân Lý (TFT) và Liên Minh Huyền Thoại.',
    bytes: 82 * 1024 * 1024,
    fileCount: 54,
    recommendedDefault: true,
    requiresGameClosed: true,
    warning: null,
  },
  {
    id: 'shader_cache',
    label: 'Shader Cache (DirectX / NVIDIA / AMD)',
    description: 'Cache shader GPU cũ khi nghi ngờ bị lỗi đồ họa hoặc khựng khung hình.',
    bytes: 610 * 1024 * 1024,
    fileCount: 28,
    recommendedDefault: false,
    requiresGameClosed: true,
    warning: 'Trận đầu sau khi dọn có thể khựng nhẹ vài giây để game tạo lại shader.',
  },
];

const DEMO_STARTUP_APPS: StartupAppEntry[] = [
  { name: 'Discord', command: 'C:\\Users\\Demo\\AppData\\Local\\Discord\\Update.exe --processStart Discord.exe', scope: 'User', heavyHint: true },
  { name: 'Steam', command: '"C:\\Program Files (x86)\\Steam\\steam.exe" -silent', scope: 'User', heavyHint: true },
  { name: 'Zalo', command: 'C:\\Users\\Demo\\AppData\\Local\\Programs\\Zalo\\Zalo.exe', scope: 'User', heavyHint: true },
  { name: 'RealtekAudio', command: 'C:\\Windows\\System32\\RtkAudUService64.exe -background', scope: 'System', heavyHint: false },
];

export async function scanJunkTargets(): Promise<JunkCategoryReport[]> {
  if (!isTauriRuntime()) return DEMO_JUNK_REPORTS;
  return invoke<JunkCategoryReport[]>('scan_junk_targets');
}

export async function cleanSelectedTargets(
  targets: CleanupTarget[],
): Promise<CleanupSummary> {
  if (!isTauriRuntime()) {
    return {
      totalBytesFreed: 512 * 1024 * 1024,
      totalFilesRemoved: 384,
      categoriesCleaned: targets,
      message: `[Demo UI] Đã mô phỏng dọn ${targets.length} mục đã chọn.`,
    };
  }
  return invoke<CleanupSummary>('clean_selected_targets', { targets });
}

export async function scanStartupApps(): Promise<StartupAppEntry[]> {
  if (!isTauriRuntime()) return DEMO_STARTUP_APPS;
  return invoke<StartupAppEntry[]>('scan_startup_apps');
}

const DEMO_SERVICES: SafeServiceInfo[] = [
  { id: 'w_search', serviceName: 'WSearch', displayName: 'Windows Search Indexer', description: 'Đánh chỉ mục file nền — hay làm đĩa chạy 100% bất chợt khi chơi game.', status: 'running', autoPauseRecommended: true },
  { id: 'bits', serviceName: 'BITS', displayName: 'Background Intelligent Transfer', description: 'Tải cập nhật Windows ngầm — dễ gây nhảy ping giữa trận (tự bật lại khi thoát).', status: 'running', autoPauseRecommended: true },
  { id: 'diag_track', serviceName: 'DiagTrack', displayName: 'Telemetry (DiagTrack)', description: 'Gửi dữ liệu chẩn đoán Microsoft chạy ngầm.', status: 'running', autoPauseRecommended: true },
  { id: 'sys_main', serviceName: 'SysMain', displayName: 'SysMain (Superfetch)', description: 'Nạp trước app vào RAM — trên ổ SSD có thể tạm dừng lúc chơi.', status: 'running', autoPauseRecommended: false },
  { id: 'wer_svc', serviceName: 'WerSvc', displayName: 'Windows Error Reporting', description: 'Thu thập báo cáo lỗi ứng dụng gửi Microsoft.', status: 'stopped', autoPauseRecommended: true },
  { id: 'spooler', serviceName: 'Spooler', displayName: 'Print Spooler (Máy in)', description: 'Hàng đợi in ấn — tạm dừng sẽ không in được cho tới khi bật lại.', status: 'running', autoPauseRecommended: false },
  { id: 'maps_broker', serviceName: 'MapsBroker', displayName: 'Downloaded Maps Manager', description: 'Cập nhật dữ liệu bản đồ offline Windows.', status: 'stopped', autoPauseRecommended: false },
];

export async function listSafeServices(): Promise<SafeServiceInfo[]> {
  if (!isTauriRuntime()) return DEMO_SERVICES;
  return invoke<SafeServiceInfo[]>('list_safe_services');
}

export async function setSafeServiceRunning(
  id: SafeServiceId,
  running: boolean,
): Promise<ActionResult> {
  if (!isTauriRuntime()) {
    return demoNoop(`Đã mô phỏng ${running ? 'bật' : 'tạm dừng'} service ${id}`);
  }
  return invoke<ActionResult>('set_safe_service_running', { id, running });
}

export async function getGraphicsOverview(): Promise<GraphicsOverview> {
  if (!isTauriRuntime()) return { ...DEMO_GRAPHICS };
  return invoke<GraphicsOverview>('get_graphics_overview');
}

export async function applyHighPerfGpuForGame(game: GameId): Promise<ActionResult> {
  if (!isTauriRuntime()) return demoNoop(`Đã mô phỏng gán GPU rời cho ${game}`);
  return invoke<ActionResult>('apply_high_perf_gpu_for_game', { game });
}

export async function applyGameGraphicsPreset(
  game: GameId,
  preset: GraphicsPreset,
): Promise<ActionResult> {
  if (!isTauriRuntime()) {
    await new Promise((resolve) => setTimeout(resolve, 900));
    if (game === 'league_of_legends') throw new Error('Không tìm thấy file cấu hình của game.');
    if (game === 'valorant') DEMO_GRAPHICS.valorantPreset = preset;
    else DEMO_GRAPHICS.tftPreset = preset;
    return demoNoop(`Đã mô phỏng áp dụng preset ${preset} cho ${game}`);
  }
  return invoke<ActionResult>('apply_game_graphics_preset', { game, preset });
}

let demoFirstScan = true;
let demoDuckBoost = true;

/** Reads launcher records (Riot, Steam, Epic, Windows); nothing is sent anywhere. */
export async function scanInstalledGames(): Promise<GameScan> {
  if (!isTauriRuntime()) {
    await new Promise((resolve) => setTimeout(resolve, 300));
    const scan: GameScan = {
      games: [
        { name: 'Valorant', source: 'riot', riotId: 'valorant', installDir: 'C:\\Riot Games\\VALORANT', boost: true },
        { name: 'Đấu Trường Chân Lý (TFT)', source: 'riot', riotId: 'teamfight_tactics', installDir: 'C:\\Riot Games\\Teamfight Tactics', boost: true },
        { name: 'Goose Goose Duck', source: 'steam', riotId: null, installDir: 'C:\\Steam\\Goose Goose Duck', boost: demoDuckBoost },
      ],
      firstScan: demoFirstScan,
      newGames: [],
    };
    demoFirstScan = false;
    return scan;
  }
  return invoke<GameScan>('scan_installed_games');
}

/** Turns Auto-Boost on or off for one non-Riot game. */
export async function setGameBoost(name: string, enabled: boolean): Promise<void> {
  if (!isTauriRuntime()) {
    demoDuckBoost = enabled;
    return;
  }
  await invoke('set_game_boost', { name, enabled });
}

export async function raiseTftFrameCap(): Promise<ActionResult> {
  if (!isTauriRuntime()) {
    await new Promise((resolve) => setTimeout(resolve, 900));
    DEMO_GRAPHICS.tftFpsCap = 120;
    DEMO_GRAPHICS.tftFpsCapTarget = null;
    return demoNoop('Đã mô phỏng nâng giới hạn TFT lên 120 FPS');
  }
  return invoke<ActionResult>('raise_tft_frame_cap');
}

const DEMO_PERF: PerfReport = {
  live: {
    id: 0,
    game: 'teamfight_tactics',
    startedAtUnix: 1798719000,
    durationSecs: 1130,
    cpuAvg: 31,
    cpuThreadAvg: 68,
    ramFreeMinMb: 3245,
    gpuAvg: 57,
    gpuTempMax: 76,
    gpuPowerLimitW: 45,
    gpuPowerMaxW: 75,
    powerLimitedShare: 1,
    heatLimitedShare: 0,
    fpsCap: 120,
    fpsCapLow: false,
    fpsAvg: null,
    fpsLow: null,
    fpsSeen: null,
    bottleneck: 'none',
  },
  liveGpu: {
    usagePercent: 53,
    temperatureC: 75.8,
    powerW: 44,
    powerLimitW: 45,
    powerMaxW: 75,
    powerLimited: true,
    heatLimited: false,
  },
  liveCpuPercent: 33,
  liveCpuThreadPercent: 71,
  liveRamFreeMb: 3410,
  liveFps: null,
  fps: { enabled: false, riotGames: false, measuring: false, problem: null },
  sessions: [
    {
      id: 3,
      game: 'valorant',
      startedAtUnix: 1798716000,
      durationSecs: 3356,
      cpuAvg: 34,
      cpuThreadAvg: 93,
      ramFreeMinMb: 5817,
      gpuAvg: 59,
      gpuTempMax: 75,
      gpuPowerLimitW: 45,
      gpuPowerMaxW: 75,
      powerLimitedShare: 0.1,
      heatLimitedShare: 0,
      fpsCap: null,
      fpsCapLow: false,
      fpsAvg: 203.7,
      fpsLow: 119.8,
      fpsSeen: null,
      bottleneck: 'cpu_thread',
    },
    {
      id: 2,
      game: 'valorant',
      startedAtUnix: 1798712000,
      durationSecs: 2460,
      cpuAvg: 48,
      cpuThreadAvg: 82,
      ramFreeMinMb: 2890,
      gpuAvg: 94,
      gpuTempMax: 81,
      gpuPowerLimitW: 45,
      gpuPowerMaxW: 75,
      powerLimitedShare: 0.9,
      heatLimitedShare: 0,
      fpsCap: null,
      fpsCapLow: false,
      fpsAvg: 171.6,
      fpsLow: 96.2,
      fpsSeen: null,
      bottleneck: 'gpu_power',
    },
    {
      id: 1,
      game: 'teamfight_tactics',
      startedAtUnix: 1798640000,
      durationSecs: 1860,
      cpuAvg: 28,
      cpuThreadAvg: null,
      ramFreeMinMb: 4040,
      gpuAvg: 40,
      gpuTempMax: 60,
      gpuPowerLimitW: 45,
      gpuPowerMaxW: 75,
      powerLimitedShare: 0,
      heatLimitedShare: 0,
      fpsCap: 60,
      fpsCapLow: true,
      fpsAvg: null,
      fpsLow: null,
      fpsSeen: 60,
      bottleneck: 'fps_cap',
    },
  ],
};

export async function getPerformanceReport(): Promise<PerfReport> {
  if (!isTauriRuntime()) return structuredClone(DEMO_PERF);
  return invoke<PerfReport>('get_performance_report');
}

export async function setFpsMeter(enabled: boolean, riotGames: boolean): Promise<void> {
  if (!isTauriRuntime()) {
    const measuring = enabled && riotGames;
    DEMO_PERF.fps = { enabled, riotGames, measuring, problem: null };
    DEMO_PERF.liveFps = measuring ? 119 : null;
    if (DEMO_PERF.live) {
      DEMO_PERF.live.fpsAvg = measuring ? 116.3 : null;
      DEMO_PERF.live.fpsLow = measuring ? 74.8 : null;
    }
    return;
  }
  await invoke('set_fps_meter', { enabled, riotGames });
}

/** Stores the FPS the player read from the in-game counter; null clears it. */
export async function setSessionFps(id: number, fps: number | null): Promise<void> {
  if (!isTauriRuntime()) {
    const session = DEMO_PERF.sessions.find((s) => s.id === id);
    if (session) session.fpsSeen = fps;
    return;
  }
  await invoke('set_session_fps', { id, fps });
}

export async function getRollbackEntries(): Promise<RollbackEntry[]> {
  if (!isTauriRuntime()) return [];
  return invoke<RollbackEntry[]>('get_rollback_entries');
}

/**
 * Shows the Windows UAC prompt. On approval this app exits and an elevated copy opens, which
 * then finishes `then` by reading it from takeStartupAction().
 */
export async function relaunchAsAdmin(then: AdminAction | null = null): Promise<void> {
  if (!isTauriRuntime()) {
    await new Promise((resolve) => setTimeout(resolve, 900));
    throw new Error('[Demo UI] Chỉ xin được quyền Admin trong app desktop.');
  }
  await invoke('relaunch_as_admin', { then });
}

export async function takeStartupAction(): Promise<AdminAction | null> {
  if (!isTauriRuntime()) return null;
  return invoke<AdminAction | null>('take_startup_action');
}

let demoAutostart = false;

export async function getAutostart(): Promise<boolean> {
  if (!isTauriRuntime()) return demoAutostart;
  return invoke<boolean>('get_autostart');
}

export async function setAutostart(enabled: boolean): Promise<void> {
  if (!isTauriRuntime()) {
    demoAutostart = enabled;
    return;
  }
  await invoke('set_autostart', { enabled });
}

let demoAlwaysAdmin = false;

export async function getAlwaysAdmin(): Promise<boolean> {
  if (!isTauriRuntime()) return demoAlwaysAdmin;
  return invoke<boolean>('get_always_admin');
}

export async function setAlwaysAdmin(enabled: boolean): Promise<void> {
  if (!isTauriRuntime()) {
    demoAlwaysAdmin = enabled;
    return;
  }
  await invoke('set_always_admin', { enabled });
}

export async function restoreAllSnapshots(): Promise<ActionResult> {
  if (!isTauriRuntime()) return demoNoop('Đã mô phỏng hoàn tác toàn bộ thay đổi');
  return invoke<ActionResult>('restore_all_snapshots');
}

export async function previewAllChanges(): Promise<PreviewChange[]> {
  if (!isTauriRuntime()) return DEMO_PREVIEW;
  return invoke<PreviewChange[]>('preview_all_changes');
}

export async function getProtectedProcessList(): Promise<string[]> {
  if (!isTauriRuntime()) return DEMO_WHITELIST;
  return invoke<string[]>('get_protected_process_list');
}
