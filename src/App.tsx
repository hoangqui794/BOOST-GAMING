import { useCallback, useEffect, useRef, useState } from 'react';
import { CheckCircle2, Download, Shield, X, XCircle } from 'lucide-react';
import { FpsCapNotice } from './components/FpsCapNotice';
import { Sidebar } from './components/Sidebar';
import { TitleBar } from './components/TitleBar';
import { Button } from './components/ui';
import {
  applyGameGraphicsPreset,
  applyHighPerfGpuForGame,
  benchmarkDnsServers,
  cleanSelectedTargets,
  closeBackgroundApp,
  flushDnsCache,
  getAlwaysAdmin,
  getAutoDns,
  getAutostart,
  getGraphicsOverview,
  getNetworkTweaksStatus,
  getProtectedProcessList,
  getRollbackEntries,
  getSystemMetrics,
  isTauriRuntime,
  listSafeServices,
  previewAllChanges,
  raiseTftFrameCap,
  relaunchAsAdmin,
  restoreAllSnapshots,
  scanInstalledGames,
  scanJunkTargets,
  scanStartupApps,
  setAlwaysAdmin,
  setAutoDns,
  setAutostart,
  setGameBoost,
  setSafeServiceRunning,
  switchDnsPreset,
  switchPowerPlan,
  takeStartupAction,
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
import { PerformancePage } from './pages/PerformancePage';
import { SecurityPage } from './pages/SecurityPage';
import { HISTORY_SLOTS } from './types';
import type {
  ActionResult,
  AdminAction,
  AutoDnsStatus,
  AutomationSettings,
  CleanupTarget,
  DnsPreset,
  GameId,
  GameScan,
  GraphicsOverview,
  GraphicsPreset,
  JunkCategoryReport,
  MetricSample,
  NavTab,
  NetworkTweaksStatus,
  OptimizerView,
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
  id: number;
  kind: 'success' | 'error';
  message: string;
}

let nextToastId = 1;

/** Snapshots that only an administrator can put back. */
const ADMIN_CATEGORIES = new Set([
  'network_dns',
  'network_qos',
  'network_qos_scope',
  'network_throttling',
  'network_tcp',
  'service',
  'auto_service',
]);

function performAdminAction(action: AdminAction): Promise<ActionResult> {
  switch (action.kind) {
    case 'dns':
      return switchDnsPreset(action.preset);
    case 'qos':
      return toggleGameQos(action.enabled);
    case 'low_latency':
      return toggleNetworkLowLatency(action.enabled);
    case 'service':
      return setSafeServiceRunning(action.id, action.running);
    case 'restore_all':
      return restoreAllSnapshots();
    case 'auto_dns':
      return setAutoDns(true);
  }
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
  const [optimizerView, setOptimizerView] = useState<OptimizerView>('auto');
  const [metrics, setMetrics] = useState<SystemMetrics | null>(null);
  const [history, setHistory] = useState<MetricSample[]>([]);
  const [graphics, setGraphics] = useState<GraphicsOverview | null>(null);
  const [tweaksStatus, setTweaksStatus] = useState<NetworkTweaksStatus | null>(null);
  const [benchmarks, setBenchmarks] = useState<PingBenchmarkResult[]>([]);
  const [gameScan, setGameScan] = useState<GameScan | null>(null);
  const [scanningGames, setScanningGames] = useState(false);
  const [showGameNews, setShowGameNews] = useState(false);
  const [snapshots, setSnapshots] = useState<RollbackEntry[]>([]);
  const [previews, setPreviews] = useState<PreviewChange[]>([]);
  const [whitelist, setWhitelist] = useState<string[]>([]);
  const [loading, setLoading] = useState(true);
  const [trimming, setTrimming] = useState(false);
  const [relaunching, setRelaunching] = useState(false);
  const [alwaysAdmin, setAlwaysAdminState] = useState(false);
  const [autoDns, setAutoDnsStatus] = useState<AutoDnsStatus | null>(null);
  const [autostart, setAutostartState] = useState(false);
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
    setToast({ id: nextToastId++, kind, message });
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

  const inGame = useRef(false);

  const recordMetrics = useCallback((m: SystemMetrics) => {
    inGame.current = m.activeGames.length > 0;
    setMetrics(m);
    setHistory((prev) => [
      ...prev.slice(-(HISTORY_SLOTS - 1)),
      { cpu: m.cpuUsagePercent, ram: m.memoryUsagePercent },
    ]);
  }, []);

  const refreshCore = useCallback(async () => {
    try {
      setLoading(true);
      const [m, g, s, nt, svcs, dns] = await Promise.all([
        getSystemMetrics(),
        getGraphicsOverview(),
        getRollbackEntries(),
        getNetworkTweaksStatus(),
        listSafeServices(),
        getAutoDns(),
      ]);
      recordMetrics(m);
      setGraphics(g);
      setSnapshots(s);
      setTweaksStatus(nt);
      setSafeServices(svcs);
      setAutoDnsStatus(dns);
    } catch (err) {
      showToast('error', extractErrorMessage(err));
    } finally {
      setLoading(false);
    }
  }, [recordMetrics, showToast]);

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
    let ticks = 0;
    const timer = window.setInterval(() => {
      if (document.hidden) return;
      // While the player is in a game, refresh only every 30 s to leave the CPU alone.
      ticks += 1;
      if (inGame.current && !document.hasFocus() && ticks % 6 !== 0) return;
      void getSystemMetrics()
        .then(recordMetrics)
        .catch(() => {});
    }, 5000);
    return () => window.clearInterval(timer);
  }, [recordMetrics]);

  // A scheduled check may have changed the DNS while another page was open.
  useEffect(() => {
    if (activeTab !== 'network') return;
    void Promise.all([getAutoDns(), getNetworkTweaksStatus()])
      .then(([dns, tweaks]) => {
        setAutoDnsStatus(dns);
        setTweaksStatus(tweaks);
      })
      .catch(() => {});
  }, [activeTab]);

  /** Resolves to the failure message, or null when the action worked. */
  const runAction = useCallback(
    async (fn: () => Promise<ActionResult>): Promise<string | null> => {
      try {
        const res = await fn();
        showToast(res.ok ? 'success' : 'error', res.message);
        await refreshCore();
        return res.ok ? null : res.message;
      } catch (err) {
        const message = extractErrorMessage(err);
        showToast('error', message);
        return message;
      }
    },
    [refreshCore, showToast],
  );

  const handleRelaunchAsAdmin = useCallback(async () => {
    try {
      setRelaunching(true);
      await relaunchAsAdmin();
    } catch (err) {
      showToast('error', extractErrorMessage(err));
      setRelaunching(false);
    }
  }, [showToast]);

  const isElevated = metrics?.isElevated ?? null;

  /**
   * Runs the action, or first asks Windows for administrator rights: on approval this window
   * closes and the elevated copy finishes the job (see the startup effect below).
   */
  const runAdminAction = useCallback(
    async (action: AdminAction): Promise<string | null> => {
      if (isElevated !== false) return runAction(() => performAdminAction(action));
      try {
        await relaunchAsAdmin(action);
        return null;
      } catch (err) {
        const message = extractErrorMessage(err);
        showToast('error', message);
        return message;
      }
    },
    [isElevated, runAction, showToast],
  );

  const handleRestoreAll = useCallback(() => {
    if (snapshots.some((s) => ADMIN_CATEGORIES.has(s.category))) {
      void runAdminAction({ kind: 'restore_all' });
    } else {
      void runAction(restoreAllSnapshots);
    }
  }, [runAction, runAdminAction, snapshots]);

  /** Looks for installed games; a manual scan always reports back, an automatic one only news. */
  const handleScanGames = useCallback(
    async (manual: boolean) => {
      try {
        setScanningGames(true);
        const scan = await scanInstalledGames();
        setGameScan(scan);
        if (scan.firstScan || scan.newGames.length > 0) setShowGameNews(true);
        else if (manual) showToast('success', `Đã quét xong, máy có ${scan.games.length} game.`);
      } catch (err) {
        if (manual) showToast('error', extractErrorMessage(err));
      } finally {
        setScanningGames(false);
      }
    },
    [showToast],
  );

  const handleGameBoost = useCallback(
    async (name: string, enabled: boolean) => {
      try {
        await setGameBoost(name, enabled);
        setGameScan(await scanInstalledGames());
        showToast(
          'success',
          enabled ? `Sẽ tự tăng tốc khi chơi ${name}.` : `Không tự tăng tốc cho ${name} nữa.`,
        );
      } catch (err) {
        showToast('error', extractErrorMessage(err));
      }
    },
    [showToast],
  );

  const startupActionTaken = useRef(false);

  useEffect(() => {
    if (startupActionTaken.current) return;
    startupActionTaken.current = true;
    void handleScanGames(false);
    void getAlwaysAdmin()
      .then(setAlwaysAdminState)
      .catch(() => {});
    void getAutostart()
      .then(setAutostartState)
      .catch(() => {});
    void takeStartupAction()
      .then((action) => {
        if (!action) return;
        if (action.kind === 'service') {
          setOptimizerView('services');
          setActiveTab('optimizer');
        } else {
          setActiveTab(action.kind === 'restore_all' ? 'security' : 'network');
        }
        void runAction(() => performAdminAction(action));
      })
      .catch(() => {});
  }, [handleScanGames, runAction]);

  const handleAlwaysAdmin = useCallback(
    async (enabled: boolean) => {
      try {
        await setAlwaysAdmin(enabled);
        setAlwaysAdminState(enabled);
        showToast(
          'success',
          enabled
            ? 'Từ lần mở sau, app sẽ xin quyền Admin ngay khi khởi động.'
            : 'App sẽ mở bằng quyền thường.',
        );
      } catch (err) {
        showToast('error', extractErrorMessage(err));
      }
    },
    [showToast],
  );

  const handleAutostart = useCallback(
    async (enabled: boolean) => {
      try {
        await setAutostart(enabled);
        setAutostartState(enabled);
        showToast(
          'success',
          enabled ? 'App sẽ tự chạy dưới khay khi bật máy.' : 'App sẽ không tự chạy khi bật máy nữa.',
        );
      } catch (err) {
        showToast('error', extractErrorMessage(err));
      }
    },
    [showToast],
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
      showToast('success', 'Đã đo xong tốc độ DNS.');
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
      void runAdminAction({ kind: 'service', id, running });
    },
    [runAdminAction],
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

  const fpsCapNotice = graphics?.tftFpsCapTarget != null && graphics.tftFpsCap !== null && (
    <FpsCapNotice
      cap={graphics.tftFpsCap}
      target={graphics.tftFpsCapTarget}
      onRaise={() => runAction(raiseTftFrameCap)}
    />
  );

  // Shown beside anything Windows only allows for administrators.
  const adminAction = metrics?.isElevated === false && (
    <Button onClick={() => void handleRelaunchAsAdmin()} disabled={relaunching}>
      <Shield className="h-4 w-4" aria-hidden="true" />
      {relaunching ? 'Chờ bạn cho phép...' : 'Mở lại bằng quyền Admin'}
    </Button>
  );

  return (
    <div className="flex h-full">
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

      <div className="flex min-w-0 flex-1 flex-col">
        <TitleBar />
        <main key={activeTab} className="min-h-0 flex-1 overflow-y-auto px-5 pt-1 pb-5 md:px-7 md:pb-7">
          <div className="mx-auto max-w-[1200px]">
            {availableUpdate && (
              <div role="status" aria-live="polite" className="mb-5 rounded-lg bg-brand p-4 text-white">
                <div className="flex flex-wrap items-center justify-between gap-3">
                  <div className="min-w-0 flex-1">
                    <p className="font-semibold">
                      Có bản cập nhật mới: v{APP_VERSION} → v{availableUpdate.info.version}
                    </p>
                    {availableUpdate.info.body && (
                      <p className="mt-1 line-clamp-2 text-[13px]">{availableUpdate.info.body}</p>
                    )}
                  </div>
                  <button
                    type="button"
                    onClick={() => void handleInstallUpdate()}
                    disabled={updatingApp}
                    className="inline-flex h-10 items-center gap-2 rounded-md bg-white px-4 font-semibold text-brand-deep transition-colors hover:bg-white/90 focus-visible:outline-white disabled:opacity-70"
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
                  <div className="mt-3 h-2 w-full overflow-hidden rounded-full bg-brand-deep">
                    <div
                      className="h-full bg-white transition-[width] duration-200"
                      style={{ width: `${updateProgress?.percent ?? 15}%` }}
                    />
                  </div>
                )}
              </div>
            )}

            {activeTab === 'overview' && (
              <OverviewPage
                metrics={metrics}
                history={history}
                gameScan={gameScan}
                scanningGames={scanningGames}
                showGameNews={showGameNews}
                onDismissGameNews={() => setShowGameNews(false)}
                onScanGames={() => void handleScanGames(true)}
                onTuneGame={() => handleSelectTab('graphics')}
                onGameBoost={(name, enabled) => void handleGameBoost(name, enabled)}
                adminAction={adminAction}
                loading={loading}
                trimming={trimming}
                snapshotCount={snapshots.length}
                onRefresh={() => void refreshCore()}
                onTrimRam={() => void handleTrimRam()}
                onCloseApp={(name) => void runAction(() => closeBackgroundApp(name))}
                onRestoreAll={handleRestoreAll}
              />
            )}

            {activeTab === 'performance' && (
              <PerformancePage
                fpsCapNotice={fpsCapNotice}
                adminAction={adminAction}
                onError={(message) => showToast('error', message)}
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
                onSwitchDns={(preset: DnsPreset) => runAdminAction({ kind: 'dns', preset })}
                autoDns={autoDns}
                onAutoDns={(enabled) =>
                  enabled ? runAdminAction({ kind: 'auto_dns' }) : runAction(() => setAutoDns(false))
                }
                onToggleQos={(enabled) => runAdminAction({ kind: 'qos', enabled })}
                onToggleLowLatency={(enabled) => runAdminAction({ kind: 'low_latency', enabled })}
              />
            )}

            {activeTab === 'graphics' && (
              <GraphicsPage
                overview={graphics}
                fpsCapNotice={fpsCapNotice}
                loading={loading}
                onToggleGameMode={(enabled) => void runAction(() => toggleGameMode(enabled))}
                onToggleTransparency={(enabled) => void runAction(() => toggleTransparency(enabled))}
                onApplyPreset={(game: GameId, preset: GraphicsPreset) =>
                  runAction(() => applyGameGraphicsPreset(game, preset))
                }
                onApplyHighPerfGpu={(game: GameId) =>
                  void runAction(() => applyHighPerfGpuForGame(game))
                }
              />
            )}

            {activeTab === 'optimizer' && (
              <OptimizerPage
                view={optimizerView}
                onViewChange={setOptimizerView}
                loading={loading}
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
                adminAction={adminAction}
                autostart={autostart}
                onAutostart={(enabled) => void handleAutostart(enabled)}
                alwaysAdmin={alwaysAdmin}
                onAlwaysAdmin={(enabled) => void handleAlwaysAdmin(enabled)}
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
                onRestoreAll={handleRestoreAll}
              />
            )}
          </div>
        </main>
      </div>

      <div
        role={toast?.kind === 'error' ? 'alert' : 'status'}
        aria-live={toast?.kind === 'error' ? 'assertive' : 'polite'}
        className="fixed right-6 bottom-6 z-50 max-w-md"
      >
        {toast && (
          <div
            key={toast.id}
            className="toast flex items-start gap-3 rounded-lg bg-ink py-3 pr-2 pl-4 text-ground shadow-xl shadow-black/50"
          >
            {toast.kind === 'success' ? (
              <CheckCircle2 className="mt-0.5 h-5 w-5 shrink-0 text-[#157a45]" aria-hidden="true" />
            ) : (
              <XCircle className="mt-0.5 h-5 w-5 shrink-0 text-danger" aria-hidden="true" />
            )}
            <p className="min-w-0 flex-1 font-semibold break-words">{toast.message}</p>
            <button
              type="button"
              onClick={() => setToast(null)}
              aria-label="Đóng thông báo"
              className="-my-1.5 flex h-10 w-10 shrink-0 items-center justify-center rounded-md hover:bg-black/10 focus-visible:outline-brand"
            >
              <X className="h-4 w-4" aria-hidden="true" />
            </button>
          </div>
        )}
      </div>
    </div>
  );
}

export default App;
