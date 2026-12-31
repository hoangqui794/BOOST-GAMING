import { useEffect, useState } from 'react';
import {
  AlertTriangle,
  BatteryCharging,
  Bot,
  Eye,
  Power,
  RefreshCw,
  Search,
  ServerCog,
  Sparkles,
  Trash2,
} from 'lucide-react';
import { formatBytes, formatPowerPlanLabel } from '../lib/format';
import type {
  AutomationSettings,
  AutomationStatus,
  CleanupTarget,
  JunkCategoryReport,
  PowerPlanMode,
  PreviewChange,
  SafeServiceId,
  SafeServiceInfo,
  StartupAppEntry,
} from '../types';

interface OptimizerPageProps {
  activePowerPlan: string | null;
  automation: AutomationStatus | null;
  trimming: boolean;
  previews: PreviewChange[];
  junkReports: JunkCategoryReport[];
  scanningJunk: boolean;
  cleaningJunk: boolean;
  startupApps: StartupAppEntry[];
  scanningStartup: boolean;
  safeServices: SafeServiceInfo[];
  isElevated: boolean;
  onSwitchPowerPlan: (mode: PowerPlanMode) => void;
  onTrimRam: () => void;
  onUpdateAutomation: (settings: AutomationSettings) => void;
  onScanJunk: () => void;
  onCleanJunk: (targets: CleanupTarget[]) => void;
  onScanStartup: () => void;
  onRefreshServices: () => void;
  onToggleService: (id: SafeServiceId, running: boolean) => void;
}

const POWER_MODES: Array<{ id: PowerPlanMode; label: string; desc: string }> = [
  { id: 'high_performance', label: 'High Performance', desc: 'Giữ xung CPU ổn định khi combat' },
  { id: 'balanced', label: 'Balanced', desc: 'Mặc định Windows, mát máy khi nghỉ' },
  { id: 'power_saver', label: 'Power Saver', desc: 'Tiết kiệm pin (không khuyên dùng khi chơi)' },
];

const RAM_THRESHOLDS = [65, 75, 80, 85] as const;

export function OptimizerPage({
  activePowerPlan,
  automation,
  trimming,
  previews,
  junkReports,
  scanningJunk,
  cleaningJunk,
  startupApps,
  scanningStartup,
  safeServices,
  isElevated,
  onSwitchPowerPlan,
  onTrimRam,
  onUpdateAutomation,
  onScanJunk,
  onCleanJunk,
  onScanStartup,
  onRefreshServices,
  onToggleService,
}: OptimizerPageProps) {
  const settings = automation?.settings;
  const [selectedTargets, setSelectedTargets] = useState<CleanupTarget[]>([
    'user_temp',
    'windows_temp',
    'recycle_bin',
    'crash_dumps',
    'riot_logs',
  ]);
  const [confirmRecycle, setConfirmRecycle] = useState(false);

  useEffect(() => {
    if (junkReports.length === 0) return;
    setSelectedTargets(
      junkReports.filter((r) => r.recommendedDefault).map((r) => r.id),
    );
    setConfirmRecycle(false);
  }, [junkReports]);

  const patch = (partial: Partial<AutomationSettings>) => {
    if (!settings) return;
    onUpdateAutomation({ ...settings, ...partial });
  };

  const toggleTarget = (id: CleanupTarget) => {
    setConfirmRecycle(false);
    setSelectedTargets((prev) =>
      prev.includes(id) ? prev.filter((item) => item !== id) : [...prev, id],
    );
  };

  const selectedBytes = junkReports
    .filter((r) => selectedTargets.includes(r.id))
    .reduce((sum, r) => sum + r.bytes, 0);

  const recycleSelectedWithItems = junkReports.some(
    (r) => r.id === 'recycle_bin' && selectedTargets.includes('recycle_bin') && (r.fileCount > 0 || r.bytes > 0),
  );

  const handleCleanClick = () => {
    if (selectedTargets.length === 0) return;
    if (recycleSelectedWithItems && !confirmRecycle) {
      setConfirmRecycle(true);
      return;
    }
    setConfirmRecycle(false);
    onCleanJunk(selectedTargets);
  };

  return (
    <div className="space-y-6">
      <div>
        <h1 className="text-2xl font-bold tracking-tight text-white">Tối ưu Hệ thống</h1>
        <p className="mt-1 text-sm text-slate-400">
          Cấu hình Auto-Boost, Auto-RAM, quét & dọn rác thông minh (Temp, Thùng rác, Logs), và kiểm tra app khởi động.
        </p>
      </div>

      {settings && (
        <section className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div className="flex items-center gap-2">
              <Bot className="h-5 w-5 text-emerald-400" aria-hidden="true" />
              <h2 className="text-lg font-semibold tracking-tight text-slate-100">
                Tự động hóa thông minh (Auto-Boost & Auto-RAM)
              </h2>
            </div>
            <button
              type="button"
              onClick={onTrimRam}
              disabled={trimming}
              className="inline-flex min-h-[44px] items-center gap-2 rounded-lg bg-emerald-600 px-4 py-2 text-xs font-semibold text-white transition-all hover:bg-emerald-500 disabled:opacity-60"
            >
              <Sparkles className={`h-4 w-4 ${trimming ? 'animate-spin' : ''}`} aria-hidden="true" />
              {trimming ? 'Đang dọn...' : 'Dọn RAM ngay'}
            </button>
          </div>

          <div className="mt-4 grid grid-cols-1 gap-3 md:grid-cols-3">
            <button
              type="button"
              onClick={() => patch({ autoBoostEnabled: !settings.autoBoostEnabled })}
              className={`flex min-h-[44px] flex-col items-start rounded-xl border p-4 text-left transition-all ${
                settings.autoBoostEnabled
                  ? 'border-emerald-500/30 bg-emerald-500/10'
                  : 'border-slate-700 bg-slate-950/60 hover:bg-slate-800/50'
              }`}
            >
              <span className="text-sm font-semibold text-white">Auto-Boost khi vào game</span>
              <span className="mt-1 text-xs text-slate-300">
                {settings.autoBoostEnabled
                  ? 'BẬT · Tự tăng Power Plan, tắt Transparency, dọn RAM khi mở game Riot & hoàn tác khi thoát'
                  : 'TẮT · Bấm để bật'}
              </span>
            </button>

            <button
              type="button"
              onClick={() => patch({ autoHideOnGame: !settings.autoHideOnGame })}
              className={`flex min-h-[44px] flex-col items-start rounded-xl border p-4 text-left transition-all ${
                settings.autoHideOnGame
                  ? 'border-blue-500/30 bg-blue-600/15'
                  : 'border-slate-700 bg-slate-950/60 hover:bg-slate-800/50'
              }`}
            >
              <span className="text-sm font-semibold text-white">Tự ẩn xuống Tray</span>
              <span className="mt-1 text-xs text-slate-300">
                {settings.autoHideOnGame
                  ? 'BẬT · Ẩn cửa sổ khi vào trận để tốn ~0% CPU'
                  : 'TẮT · Giữ nguyên cửa sổ'}
              </span>
            </button>

            <button
              type="button"
              onClick={() => patch({ autoRamCleanEnabled: !settings.autoRamCleanEnabled })}
              className={`flex min-h-[44px] flex-col items-start rounded-xl border p-4 text-left transition-all ${
                settings.autoRamCleanEnabled
                  ? 'border-emerald-500/30 bg-emerald-500/10'
                  : 'border-slate-700 bg-slate-950/60 hover:bg-slate-800/50'
              }`}
            >
              <span className="text-sm font-semibold text-white">Tự động dọn RAM</span>
              <span className="mt-1 text-xs text-slate-300">
                {settings.autoRamCleanEnabled
                  ? `BẬT · Trim working-set khi RAM ≥ ${settings.ramThresholdPercent}% (cooldown ${settings.ramCooldownSecs}s)`
                  : 'TẮT · Chỉ dọn thủ công'}
              </span>
            </button>

            <button
              type="button"
              onClick={() => patch({ inGameSmartCooldown: !settings.inGameSmartCooldown })}
              className={`flex min-h-[44px] flex-col items-start rounded-xl border p-4 text-left transition-all ${
                settings.inGameSmartCooldown
                  ? 'border-blue-500/30 bg-blue-600/15'
                  : 'border-slate-700 bg-slate-950/60 hover:bg-slate-800/50'
              }`}
            >
              <span className="text-sm font-semibold text-white">Chống khựng trong trận</span>
              <span className="mt-1 text-xs text-slate-300">
                {settings.inGameSmartCooldown
                  ? 'BẬT · Khi đang chơi Riot, nâng ngưỡng RAM ≥80% & giãn cooldown 180s'
                  : 'TẮT · Dùng ngưỡng cố định cả khi trong trận'}
              </span>
            </button>

            <button
              type="button"
              onClick={() =>
                patch({ autoPauseServicesOnGame: !settings.autoPauseServicesOnGame })
              }
              className={`flex min-h-[44px] flex-col items-start rounded-xl border p-4 text-left transition-all md:col-span-2 ${
                settings.autoPauseServicesOnGame
                  ? 'border-amber-500/30 bg-amber-500/10'
                  : 'border-slate-700 bg-slate-950/60 hover:bg-slate-800/50'
              }`}
            >
              <span className="text-sm font-semibold text-white">
                Tạm dừng Service thừa khi vào game
              </span>
              <span className="mt-1 text-xs text-slate-300">
                {settings.autoPauseServicesOnGame
                  ? 'BẬT · Tự dừng WSearch, BITS, DiagTrack, WerSvc khi mở game Riot & tự bật lại khi thoát (cần Admin)'
                  : 'TẮT · Giữ nguyên trạng thái Windows Service'}
              </span>
            </button>
          </div>

          <div className="mt-4 flex flex-wrap items-center gap-2">
            <span className="text-xs text-slate-400">Ngưỡng Auto-RAM:</span>
            {RAM_THRESHOLDS.map((th) => (
              <button
                key={th}
                type="button"
                onClick={() => patch({ ramThresholdPercent: th })}
                className={`min-h-[36px] rounded-full border px-3 text-xs font-semibold transition-all ${
                  settings.ramThresholdPercent === th
                    ? 'border-blue-500/40 bg-blue-600/20 text-blue-300'
                    : 'border-slate-700 bg-slate-950/60 text-slate-300 hover:bg-slate-800'
                }`}
              >
                ≥ {th}%
              </button>
            ))}
            <span className="ml-auto text-xs text-slate-400">
              Cooldown hiện tại: {settings.ramCooldownSecs}s · Đã dọn tự động: {automation.totalAutoRamCleans} lần
            </span>
          </div>
        </section>
      )}

      <section className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2">
            <Trash2 className="h-5 w-5 text-emerald-400" aria-hidden="true" />
            <div>
              <h2 className="text-lg font-semibold tracking-tight text-slate-100">
                Quét & Dọn Rác Hệ Thống (Smart Cleaner)
              </h2>
              <p className="text-xs text-slate-400">
                Quét dung lượng trước khi xóa: %TEMP%, Windows\Temp, Thùng rác, Crash Dumps, Riot Logs và Shader Cache.
              </p>
            </div>
          </div>

          <div className="flex flex-wrap items-center gap-2">
            <button
              type="button"
              onClick={onScanJunk}
              disabled={scanningJunk || cleaningJunk}
              className="inline-flex min-h-[44px] items-center gap-2 rounded-lg border border-slate-700 bg-transparent px-4 py-2 text-sm font-medium text-slate-200 transition-all hover:bg-slate-800/60 disabled:opacity-60"
            >
              <Search className={`h-4 w-4 ${scanningJunk ? 'animate-spin' : ''}`} aria-hidden="true" />
              {scanningJunk ? 'Đang quét...' : 'Quét rác ngay'}
            </button>
            <button
              type="button"
              onClick={handleCleanClick}
              disabled={
                cleaningJunk ||
                scanningJunk ||
                junkReports.length === 0 ||
                selectedTargets.length === 0
              }
              className={`inline-flex min-h-[44px] items-center gap-2 rounded-lg px-4 py-2 text-sm font-medium text-white shadow-sm transition-all active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-50 ${
                confirmRecycle ? 'bg-rose-600 hover:bg-rose-500' : 'bg-blue-600 hover:bg-blue-500'
              }`}
            >
              <Trash2 className="h-4 w-4" aria-hidden="true" />
              {cleaningJunk
                ? 'Đang dọn...'
                : confirmRecycle
                  ? 'Xác nhận xóa Thùng rác?'
                  : `Dọn các mục đã chọn (${formatBytes(selectedBytes)})`}
            </button>
          </div>
        </div>

        {junkReports.length === 0 ? (
          <div className="mt-4 rounded-xl border border-dashed border-slate-700/80 p-8 text-center">
            <Search className="mx-auto h-6 w-6 text-slate-500" aria-hidden="true" />
            <p className="mt-2 text-sm text-slate-400">
              Bấm <strong className="text-slate-200">Quét rác ngay</strong> để thống kê dung lượng từng nhóm trước khi dọn an toàn.
            </p>
          </div>
        ) : (
          <div className="mt-4 grid grid-cols-1 gap-3 md:grid-cols-2">
            {junkReports.map((item) => {
              const checked = selectedTargets.includes(item.id);
              return (
                <label
                  key={item.id}
                  className={`flex cursor-pointer items-start gap-3 rounded-xl border p-4 transition-all ${
                    checked
                      ? 'border-blue-500/40 bg-blue-600/10'
                      : 'border-slate-800/80 bg-slate-950/60 hover:border-slate-700'
                  }`}
                >
                  <input
                    type="checkbox"
                    checked={checked}
                    onChange={() => toggleTarget(item.id)}
                    className="mt-1 h-4 w-4 shrink-0 accent-blue-500"
                  />
                  <div className="min-w-0 flex-1">
                    <div className="flex flex-wrap items-center justify-between gap-2">
                      <span className="text-sm font-semibold text-white">{item.label}</span>
                      <span className="rounded-full border border-slate-700 bg-slate-900 px-2.5 py-0.5 font-mono text-xs font-semibold text-emerald-300">
                        {formatBytes(item.bytes)}
                      </span>
                    </div>
                    <p className="mt-1 text-xs leading-relaxed text-slate-400">{item.description}</p>
                    <div className="mt-2 flex flex-wrap items-center gap-2 text-[11px] text-slate-400">
                      <span>{item.fileCount} mục</span>
                      {item.requiresGameClosed && (
                        <span className="rounded-full border border-slate-700 bg-slate-800/70 px-2 py-0.5 text-slate-300">
                          Cần đóng game
                        </span>
                      )}
                    </div>
                    {item.warning && (
                      <div className="mt-2 flex items-start gap-1.5 rounded-lg border border-amber-500/20 bg-amber-500/10 px-2.5 py-1.5 text-[11px] text-amber-300">
                        <AlertTriangle className="mt-0.5 h-3.5 w-3.5 shrink-0" aria-hidden="true" />
                        <span>{item.warning}</span>
                      </div>
                    )}
                  </div>
                </label>
              );
            })}
          </div>
        )}

        <p className="mt-4 text-xs leading-relaxed text-slate-400">
          Bảo vệ an toàn: RiotBoost chủ đích <strong className="text-slate-200">KHÔNG</strong> xóa{' '}
          <code className="rounded bg-slate-800 px-1 py-0.5 font-mono text-slate-300">Windows Prefetch</code>{' '}
          (làm chậm mở ứng dụng/game) và <strong className="text-slate-200">KHÔNG</strong> chạm cookie, mật khẩu hay phiên đăng nhập trình duyệt.
        </p>
      </section>

      <section className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2">
            <Power className="h-5 w-5 text-amber-400" aria-hidden="true" />
            <div>
              <h2 className="text-lg font-semibold tracking-tight text-slate-100">
                Quét Ứng dụng Khởi động cùng Windows (Startup Scanner)
              </h2>
              <p className="text-xs text-slate-400">
                Chế độ chỉ đọc từ Registry Run — phát hiện app gây nặng RAM ngay khi bật máy (tắt an toàn trong Task Manager → Startup Apps).
              </p>
            </div>
          </div>
          <button
            type="button"
            onClick={onScanStartup}
            disabled={scanningStartup}
            className="inline-flex min-h-[44px] items-center gap-2 rounded-lg border border-slate-700 bg-transparent px-4 py-2 text-sm font-medium text-slate-200 transition-all hover:bg-slate-800/60 disabled:opacity-60"
          >
            <Search className={`h-4 w-4 ${scanningStartup ? 'animate-spin' : ''}`} aria-hidden="true" />
            {scanningStartup ? 'Đang quét...' : 'Quét Startup'}
          </button>
        </div>

        {startupApps.length === 0 ? (
          <p className="mt-4 rounded-xl border border-dashed border-slate-700/80 p-6 text-center text-sm text-slate-400">
            Bấm <strong className="text-slate-200">Quét Startup</strong> để xem danh sách app tự chạy cùng Windows.
          </p>
        ) : (
          <div className="mt-4 overflow-x-auto">
            <table className="w-full text-left text-sm">
              <thead>
                <tr className="border-b border-slate-800/80 text-xs text-slate-400">
                  <th className="pb-2.5 font-medium">Ứng dụng</th>
                  <th className="pb-2.5 font-medium">Phạm vi</th>
                  <th className="pb-2.5 font-medium">Đánh giá</th>
                  <th className="pb-2.5 font-medium">Đường dẫn lệnh</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-800/60 text-xs text-slate-300">
                {startupApps.map((app) => (
                  <tr key={`${app.scope}-${app.name}`}>
                    <td className="py-2.5 pr-3 font-medium text-white">{app.name}</td>
                    <td className="py-2.5 pr-3">
                      <span className="rounded-full border border-slate-700 bg-slate-800/70 px-2 py-0.5 text-[11px] text-slate-200">
                        {app.scope}
                      </span>
                    </td>
                    <td className="py-2.5 pr-3">
                      {app.heavyHint ? (
                        <span className="rounded-full border border-amber-500/20 bg-amber-500/10 px-2.5 py-0.5 font-semibold text-amber-400">
                          Gây nặng RAM khi mở máy
                        </span>
                      ) : (
                        <span className="text-slate-400">Bình thường</span>
                      )}
                    </td>
                    <td className="max-w-xs truncate py-2.5 font-mono text-[11px] text-slate-400" title={app.command}>
                      {app.command}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      <section className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2">
            <ServerCog className="h-5 w-5 text-blue-400" aria-hidden="true" />
            <div>
              <h2 className="text-lg font-semibold tracking-tight text-slate-100">
                Quản lý Windows Service an toàn (Allow-list)
              </h2>
              <p className="text-xs text-slate-400">
                Chỉ tác động đúng 7 service không thiết yếu khi chơi game — luôn có snapshot để bật lại 1 chạm.
              </p>
            </div>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            {!isElevated && (
              <span className="rounded-full border border-amber-500/20 bg-amber-500/10 px-2.5 py-0.5 text-xs font-semibold text-amber-400">
                Cần chạy Admin để Dừng/Bật
              </span>
            )}
            <button
              type="button"
              onClick={onRefreshServices}
              className="inline-flex min-h-[44px] items-center gap-2 rounded-lg border border-slate-700 bg-transparent px-4 py-2 text-xs font-medium text-slate-200 transition-all hover:bg-slate-800/60"
            >
              <RefreshCw className="h-4 w-4" aria-hidden="true" />
              Làm mới trạng thái
            </button>
          </div>
        </div>

        <div className="mt-4 overflow-x-auto">
          <table className="w-full text-left text-sm">
            <thead>
              <tr className="border-b border-slate-800/80 text-xs text-slate-400">
                <th className="pb-2.5 font-medium">Service</th>
                <th className="pb-2.5 font-medium">Trạng thái</th>
                <th className="pb-2.5 font-medium">Tác dụng & Lưu ý</th>
                <th className="pb-2.5 text-right font-medium">Hành động</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-800/60 text-xs text-slate-300">
              {safeServices.map((svc) => {
                const isRunning = svc.status === 'running';
                const missing = svc.status === 'not_installed';
                return (
                  <tr key={svc.id}>
                    <td className="py-3 pr-3">
                      <p className="font-semibold text-white">{svc.displayName}</p>
                      <div className="mt-0.5 flex items-center gap-1.5">
                        <code className="font-mono text-[11px] text-slate-400">
                          {svc.serviceName}
                        </code>
                        {svc.autoPauseRecommended && (
                          <span className="rounded-full border border-blue-500/20 bg-blue-500/10 px-2 py-0.5 text-[10px] font-semibold text-blue-300">
                            Auto-Pause
                          </span>
                        )}
                      </div>
                    </td>
                    <td className="py-3 pr-3">
                      <span
                        className={`rounded-full border px-2.5 py-0.5 text-[11px] font-semibold ${
                          isRunning
                            ? 'border-emerald-500/20 bg-emerald-500/10 text-emerald-400'
                            : missing
                              ? 'border-slate-800 bg-slate-900 text-slate-500'
                              : 'border-slate-700 bg-slate-800/70 text-slate-300'
                        }`}
                      >
                        {isRunning
                          ? 'Đang chạy'
                          : svc.status === 'stopped'
                            ? 'Đã dừng'
                            : svc.status === 'pending'
                              ? 'Đang chuyển'
                              : missing
                                ? 'Không có'
                                : 'Chưa rõ'}
                      </span>
                    </td>
                    <td className="py-3 pr-3 text-slate-400">{svc.description}</td>
                    <td className="py-3 text-right">
                      <button
                        type="button"
                        disabled={missing}
                        onClick={() => onToggleService(svc.id, !isRunning)}
                        className={`inline-flex min-h-[36px] items-center rounded-lg px-3 py-1.5 text-xs font-semibold transition-all disabled:cursor-not-allowed disabled:opacity-40 ${
                          isRunning
                            ? 'border border-amber-500/30 bg-amber-500/10 text-amber-300 hover:bg-amber-500/20'
                            : 'bg-blue-600 text-white hover:bg-blue-500'
                        }`}
                      >
                        {isRunning ? 'Tạm dừng' : 'Bật lại'}
                      </button>
                    </td>
                  </tr>
                );
              })}
            </tbody>
          </table>
        </div>

        <p className="mt-4 text-xs leading-relaxed text-slate-400">
          Tuyệt đối khóa cứng danh sách — không bao giờ chạm{' '}
          <code className="rounded bg-slate-800 px-1 py-0.5 font-mono text-slate-200">vgc</code>{' '}
          (Vanguard),{' '}
          <code className="rounded bg-slate-800 px-1 py-0.5 font-mono text-slate-200">WinDefend</code>,{' '}
          <code className="rounded bg-slate-800 px-1 py-0.5 font-mono text-slate-200">Dhcp</code>, Wi-Fi hay âm thanh Windows.
        </p>
      </section>

      <section className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div className="flex items-center gap-2">
            <BatteryCharging className="h-5 w-5 text-blue-400" aria-hidden="true" />
            <h2 className="text-lg font-semibold tracking-tight text-slate-100">Power Plan</h2>
          </div>
          <span className="rounded-full border border-slate-700 bg-slate-800/60 px-2.5 py-0.5 text-xs font-semibold text-slate-200">
            Hiện tại: {formatPowerPlanLabel(activePowerPlan)}
          </span>
        </div>

        <div className="mt-4 grid grid-cols-1 gap-3 sm:grid-cols-3">
          {POWER_MODES.map((mode) => (
            <button
              key={mode.id}
              type="button"
              onClick={() => onSwitchPowerPlan(mode.id)}
              className="flex min-h-[44px] flex-col items-start rounded-xl border border-slate-700/80 bg-slate-950/60 p-4 text-left transition-all duration-200 hover:border-blue-500/60 hover:bg-blue-600/10 active:scale-[0.98]"
            >
              <span className="text-sm font-semibold text-white">{mode.label}</span>
              <span className="mt-1 text-xs text-slate-400">{mode.desc}</span>
            </button>
          ))}
        </div>
      </section>

      <section className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md">
        <div className="flex items-center gap-2">
          <Eye className="h-5 w-5 text-indigo-400" aria-hidden="true" />
          <h2 className="text-lg font-semibold tracking-tight text-slate-100">
            Dry-Run Preview — Minh bạch 100% lệnh hệ thống
          </h2>
        </div>

        <div className="mt-4 overflow-x-auto">
          <table className="w-full text-left text-sm">
            <thead>
              <tr className="border-b border-slate-800/80 text-xs text-slate-400">
                <th className="pb-2.5 font-medium">Nhóm</th>
                <th className="pb-2.5 font-medium">Lệnh / Đích tác động</th>
                <th className="pb-2.5 font-medium">Mô tả</th>
                <th className="pb-2.5 font-medium">Quyền</th>
              </tr>
            </thead>
            <tbody className="divide-y divide-slate-800/60">
              {previews.map((p, idx) => (
                <tr key={`${p.category}-${idx}`} className="text-slate-300">
                  <td className="py-3 pr-3 font-medium text-white">{p.category}</td>
                  <td className="py-3 pr-3 font-mono text-xs text-blue-300">{p.target}</td>
                  <td className="py-3 pr-3 text-xs">{p.action}</td>
                  <td className="py-3">
                    {p.requiresAdmin ? (
                      <span className="rounded-full border border-amber-500/20 bg-amber-500/10 px-2.5 py-0.5 text-xs font-semibold text-amber-400">
                        Admin
                      </span>
                    ) : (
                      <span className="rounded-full border border-emerald-500/20 bg-emerald-500/10 px-2.5 py-0.5 text-xs font-semibold text-emerald-400">
                        User
                      </span>
                    )}
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      </section>
    </div>
  );
}
