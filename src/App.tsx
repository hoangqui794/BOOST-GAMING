import { useCallback, useEffect, useState } from 'react';
import { CheckCircle2, Download, X, XCircle } from 'lucide-react';
import { Sidebar } from './components/Sidebar';
import {
  applyGameGraphicsPreset,
  applyHighPerfGpuForGame,
  benchmarkDnsServers,
  cleanSelectedTargets,
  closeBackgroundApp,
  flushDnsCache,
  getGraphicsOverview,
  getNetworkTweaksStatus,
  getProtectedProcessList,
  getRollbackEntries,
  getSystemMetrics,
  isTauriRuntime,
  listSafeServices,
  previewAllChanges,
  restoreAllSnapshots,
  scanJunkTargets,
  scanStartupApps,
  setSafeServiceRunning,
  switchDnsPreset,
  switchPowerPlan,
  toggleGameMode,
  toggleGameQos,
  toggleNetworkLowLatency,
  toggleTransparency,
  trimRamNow,
  updateAutomationSettings,
} from './lib/ipc';
import {
  APP_VERSION,
  checkForAppUpdate,
  installAppUpdate,
  type PendingUpdate,
  type UpdateProgress,
} from './lib/updater';
import { GraphicsPage } from './pages/GraphicsPage';
import { NetworkPage } from './pages/NetworkPage';
import { OptimizerPage } from './pages/OptimizerPage';
import { OverviewPage } from './pages/OverviewPage';
import { SecurityPage } from './pages/SecurityPage';
import type {
  ActionResult,
  AutomationSettings,
  CleanupTarget,
  DnsPreset,
  GameId,
  GraphicsOverview,
  GraphicsPreset,
  JunkCategoryReport,
  NavTab,
  NetworkTweaksStatus,
  PingBenchmarkResult,
  PowerPlanMode,
  PreviewChange,
  RollbackEntry,
  SafeServiceId,
  SafeServiceInfo,
  StartupAppEntry,
  SystemMetrics,
} from './types';

interface ToastState {
  kind: 'success' | 'error';
  message: string;
}

function extractErrorMessage(err: unknown): string {
  if (err && typeof err === 'object' && 'message' in err && typeof err.message === 'string') {
    return err.message;
  }
  if (err instanceof Error) return err.message;
  return 'Đã xảy ra lỗi không xác định.';
}

export function App() {
  const [activeTab, setActiveTab] = useState<NavTab>('overview');
  const [metrics, setMetrics] = useState<SystemMetrics | null>(null);
  const [graphics, setGraphics] = useState<GraphicsOverview | null>(null);
  const [tweaksStatus, setTweaksStatus] = useState<NetworkTweaksStatus | null>(null);
  const [benchmarks, setBenchmarks] = useState<PingBenchmarkResult[]>([]);
  const [snapshots, setSnapshots] = useState<RollbackEntry[]>([]);
  const [previews, setPreviews] = useState<PreviewChange[]>([]);
  const [whitelist, setWhitelist] = useState<string[]>([]);
  const [loading, setLoading] = useState(true);
  const [trimming, setTrimming] = useState(false);
  const [benchmarking, setBenchmarking] = useState(false);
  const [junkReports, setJunkReports] = useState<JunkCategoryReport[]>([]);
  const [scanningJunk, setScanningJunk] = useState(false);
  const [cleaningJunk, setCleaningJunk] = useState(false);
  const [startupApps, setStartupApps] = useState<StartupAppEntry[]>([]);
  const [scanningStartup, setScanningStartup] = useState(false);
  const [safeServices, setSafeServices] = useState<SafeServiceInfo[]>([]);
  const [availableUpdate, setAvailableUpdate] = useState<PendingUpdate | null>(null);
  const [checkingUpdate, setCheckingUpdate] = useState(false);
  const [updatingApp, setUpdatingApp] = useState(false);
  const [updateProgress, setUpdateProgress] = useState<UpdateProgress | null>(null);
  const [toast, setToast] = useState<ToastState | null>(null);

  const isDemoMode = !isTauriRuntime();

  const showToast = useCallback((kind: 'success' | 'error', message: string) => {
    setToast({ kind, message });
  }, []);

  useEffect(() => {
    if (!toast) return;
    const t = window.setTimeout(() => setToast(null), 5000);
    return () => window.clearTimeout(t);
  }, [toast]);

  const handleSelectTab = useCallback((tab: NavTab) => {
    setActiveTab(tab);
    setToast(null);
  }, []);

  const refreshCore = useCallback(async () => {
    try {
      setLoading(true);
      const [m, g, s, nt, svcs] = await Promise.all([
        getSystemMetrics(),
        getGraphicsOverview(),
        getRollbackEntries(),
        getNetworkTweaksStatus(),
        listSafeServices(),
      ]);
      setMetrics(m);
      setGraphics(g);
      setSnapshots(s);
      setTweaksStatus(nt);
      setSafeServices(svcs);
    } catch (err) {
      showToast('error', extractErrorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [showToast]);

  useEffect(() => {
    void refreshCore();
    void Promise.all([previewAllChanges(), getProtectedProcessList()]).then(
      ([p, w]) => {
        setPreviews(p);
        setWhitelist(w);
      },
    );
  }, [refreshCore]);

  // Low-overhead polling: pauses automatically when the window is hidden or in tray.
  useEffect(() => {
    const timer = window.setInterval(() => {
      if (document.hidden) return;
      void getSystemMetrics()
        .then((m) => setMetrics(m))
        .catch(() => {});
    }, 5000);
    return () => window.clearInterval(timer);
  }, []);

  const runAction = useCallback(
    async (fn: () => Promise<ActionResult>) => {
      try {
        const res = await fn();
        showToast(res.ok ? 'success' : 'error', res.message);
        await refreshCore();
      } catch (err) {
        showToast('error', extractErrorMessage(err));
      }
    },
    [refreshCore, showToast],
  );

  const handleTrimRam = useCallback(async () => {
    try {
      setTrimming(true);
      const res = await trimRamNow();
      showToast(
        'success',
        `Đã giải phóng ~${res.freedMb} MB RAM (${res.trimmedProcesses} tiến trình được tối ưu).`,
      );
      await refreshCore();
    } catch (err) {
      showToast('error', extractErrorMessage(err));
    } finally {
      setTrimming(false);
    }
  }, [refreshCore, showToast]);

  const handleUpdateAutomation = useCallback(
    async (settings: AutomationSettings) => {
      try {
        await updateAutomationSettings(settings);
        showToast('success', 'Đã lưu cài đặt tự động hóa.');
        await refreshCore();
      } catch (err) {
        showToast('error', extractErrorMessage(err));
      }
    },
    [refreshCore, showToast],
  );

  const handleBenchmark = useCallback(async () => {
    try {
      setBenchmarking(true);
      const results = await benchmarkDnsServers();
      setBenchmarks(results);
      showToast('success', 'Đã hoàn thành đo Ping / Jitter DNS.');
    } catch (err) {
      showToast('error', extractErrorMessage(err));
    } finally {
      setBenchmarking(false);
    }
  }, [showToast]);

  const handleScanJunk = useCallback(async () => {
    try {
      setScanningJunk(true);
      const reports = await scanJunkTargets();
      setJunkReports(reports);
      showToast('success', 'Đã quét xong các mục rác an toàn.');
    } catch (err) {
      showToast('error', extractErrorMessage(err));
    } finally {
      setScanningJunk(false);
    }
  }, [showToast]);

  const handleCleanJunk = useCallback(
    async (targets: CleanupTarget[]) => {
      try {
        setCleaningJunk(true);
        const summary = await cleanSelectedTargets(targets);
        showToast('success', summary.message);
        const refreshed = await scanJunkTargets();
        setJunkReports(refreshed);
      } catch (err) {
        showToast('error', extractErrorMessage(err));
      } finally {
        setCleaningJunk(false);
      }
    },
    [showToast],
  );

  const handleScanStartup = useCallback(async () => {
    try {
      setScanningStartup(true);
      const apps = await scanStartupApps();
      setStartupApps(apps);
      showToast('success', `Đã quét thấy ${apps.length} mục khởi động cùng Windows.`);
    } catch (err) {
      showToast('error', extractErrorMessage(err));
    } finally {
      setScanningStartup(false);
    }
  }, [showToast]);

  const handleRefreshServices = useCallback(async () => {
    try {
      const svcs = await listSafeServices();
      setSafeServices(svcs);
      showToast('success', 'Đã làm mới trạng thái Windows Service.');
    } catch (err) {
      showToast('error', extractErrorMessage(err));
    }
  }, [showToast]);

  const handleToggleService = useCallback(
    (id: SafeServiceId, running: boolean) => {
      void runAction(() => setSafeServiceRunning(id, running));
    },
    [runAction],
  );

  const handleCheckUpdate = useCallback(
    async (manual: boolean) => {
      try {
        if (manual) setCheckingUpdate(true);
        const found = await checkForAppUpdate();
        setAvailableUpdate(found);
        if (manual) {
          if (found) {
            showToast('success', `Đã tìm thấy bản cập nhật mới v${found.info.version}!`);
          } else {
            showToast('success', `Bạn đang dùng phiên bản mới nhất (v${APP_VERSION}).`);
          }
        }
      } catch {
        if (manual) {
          showToast(
            'error',
            'Chưa có bản phát hành (latest.json) trên GitHub Releases hoặc không có mạng.',
          );
        }
      } finally {
        if (manual) setCheckingUpdate(false);
      }
    },
    [showToast],
  );

  useEffect(() => {
    if (!isTauriRuntime()) return;
    const timer = window.setTimeout(() => {
      void handleCheckUpdate(false);
    }, 3000);
    return () => window.clearTimeout(timer);
  }, [handleCheckUpdate]);

  const handleInstallUpdate = useCallback(async () => {
    if (!availableUpdate || updatingApp) return;
    try {
      setUpdatingApp(true);
      setUpdateProgress({ downloadedBytes: 0, totalBytes: null, percent: 0 });
      await installAppUpdate(availableUpdate.update, (progress) => {
        setUpdateProgress(progress);
      });
    } catch (err) {
      showToast('error', extractErrorMessage(err));
      setUpdatingApp(false);
      setUpdateProgress(null);
    }
  }, [availableUpdate, updatingApp, showToast]);

  return (
    <div className="flex min-h-screen flex-col bg-[#0B0F17] text-slate-100 lg:flex-row">
      <Sidebar
        activeTab={activeTab}
        onSelectTab={handleSelectTab}
        activeGameCount={metrics?.activeGames.length ?? 0}
        isDemoMode={isDemoMode}
        availableVersion={availableUpdate?.info.version ?? null}
        checkingUpdate={checkingUpdate}
        updatingApp={updatingApp}
        onCheckUpdate={() => void handleCheckUpdate(true)}
        onInstallUpdate={() => void handleInstallUpdate()}
      />

      <main className="min-w-0 flex-1 p-5 sm:p-8">
        {availableUpdate && (
          <div
            role="status"
            aria-live="polite"
            className="mb-5 rounded-xl border border-blue-500/30 bg-blue-600/15 p-4 text-sm text-blue-100"
          >
            <div className="flex flex-wrap items-center justify-between gap-3">
              <div className="min-w-0 flex-1">
                <p className="font-semibold text-white">
                  Có bản cập nhật mới: v{APP_VERSION} → v{availableUpdate.info.version}
                </p>
                {availableUpdate.info.body && (
                  <p className="mt-1 line-clamp-2 text-xs text-blue-200/80">
                    {availableUpdate.info.body}
                  </p>
                )}
              </div>
              <button
                type="button"
                onClick={() => void handleInstallUpdate()}
                disabled={updatingApp}
                className="inline-flex min-h-[44px] items-center gap-2 rounded-lg bg-emerald-600 px-4 py-2 text-xs font-semibold text-white shadow-sm transition-all hover:bg-emerald-500 disabled:opacity-60"
              >
                <Download className="h-4 w-4" aria-hidden="true" />
                {updatingApp
                  ? updateProgress?.percent !== null && updateProgress?.percent !== undefined
                    ? `Đang tải ${updateProgress.percent}%...`
                    : 'Đang tải & cài...'
                  : 'Cập nhật & khởi động lại'}
              </button>
            </div>
            {updatingApp && (
              <div className="mt-3 h-2 w-full overflow-hidden rounded-full bg-slate-900/80">
                <div
                  className="h-full rounded-full bg-emerald-400 transition-all duration-200"
                  style={{ width: `${updateProgress?.percent ?? 15}%` }}
                />
              </div>
            )}
          </div>
        )}
        {toast && (
          <div
            role="status"
            aria-live="polite"
            className={`mb-5 flex items-center justify-between gap-3 rounded-xl border px-4 py-3 text-sm ${
              toast.kind === 'success'
                ? 'border-emerald-500/30 bg-emerald-500/10 text-emerald-200'
                : 'border-rose-500/30 bg-rose-500/10 text-rose-200'
            }`}
          >
            <div className="flex items-center gap-2.5">
              {toast.kind === 'success' ? (
                <CheckCircle2 className="h-4 w-4 shrink-0 text-emerald-400" aria-hidden="true" />
              ) : (
                <XCircle className="h-4 w-4 shrink-0 text-rose-400" aria-hidden="true" />
              )}
              <span>{toast.message}</span>
            </div>
            <button
              type="button"
              onClick={() => setToast(null)}
              aria-label="Đóng thông báo"
              className="flex h-8 w-8 items-center justify-center rounded-lg hover:bg-white/10"
            >
              <X className="h-4 w-4" aria-hidden="true" />
            </button>
          </div>
        )}

        {activeTab === 'overview' && (
          <OverviewPage
            metrics={metrics}
            loading={loading}
            trimming={trimming}
            snapshotCount={snapshots.length}
            onRefresh={() => void refreshCore()}
            onTrimRam={() => void handleTrimRam()}
            onCloseApp={(name) => void runAction(() => closeBackgroundApp(name))}
            onRestoreAll={() => void runAction(restoreAllSnapshots)}
          />
        )}

        {activeTab === 'network' && (
          <NetworkPage
            benchmarks={benchmarks}
            benchmarking={benchmarking}
            isElevated={metrics?.isElevated ?? false}
            tweaksStatus={tweaksStatus}
            onRunBenchmark={() => void handleBenchmark()}
            onFlushDns={() => void runAction(flushDnsCache)}
            onSwitchDns={(preset: DnsPreset) => void runAction(() => switchDnsPreset(preset))}
            onToggleQos={(enabled) => void runAction(() => toggleGameQos(enabled))}
            onToggleLowLatency={(enabled) => void runAction(() => toggleNetworkLowLatency(enabled))}
          />
        )}

        {activeTab === 'graphics' && (
          <GraphicsPage
            overview={graphics}
            loading={loading}
            onToggleGameMode={(enabled) => void runAction(() => toggleGameMode(enabled))}
            onToggleTransparency={(enabled) => void runAction(() => toggleTransparency(enabled))}
            onApplyPreset={(game: GameId, preset: GraphicsPreset) =>
              void runAction(() => applyGameGraphicsPreset(game, preset))
            }
            onApplyHighPerfGpu={(game: GameId) =>
              void runAction(() => applyHighPerfGpuForGame(game))
            }
          />
        )}

        {activeTab === 'optimizer' && (
          <OptimizerPage
            activePowerPlan={metrics?.activePowerPlan ?? null}
            automation={metrics?.automation ?? null}
            trimming={trimming}
            previews={previews}
            junkReports={junkReports}
            scanningJunk={scanningJunk}
            cleaningJunk={cleaningJunk}
            startupApps={startupApps}
            scanningStartup={scanningStartup}
            safeServices={safeServices}
            isElevated={metrics?.isElevated ?? false}
            onSwitchPowerPlan={(mode: PowerPlanMode) => void runAction(() => switchPowerPlan(mode))}
            onTrimRam={() => void handleTrimRam()}
            onUpdateAutomation={(s) => void handleUpdateAutomation(s)}
            onScanJunk={() => void handleScanJunk()}
            onCleanJunk={(targets) => void handleCleanJunk(targets)}
            onScanStartup={() => void handleScanStartup()}
            onRefreshServices={() => void handleRefreshServices()}
            onToggleService={handleToggleService}
          />
        )}

        {activeTab === 'security' && (
          <SecurityPage
            snapshots={snapshots}
            whitelist={whitelist}
            onRestoreAll={() => void runAction(restoreAllSnapshots)}
          />
        )}
      </main>
    </div>
  );
}

export default App;
