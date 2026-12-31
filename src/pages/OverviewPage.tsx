import { useState } from 'react';
import {
  AlertTriangle,
  Cpu,
  Gamepad2,
  MemoryStick,
  RefreshCw,
  RotateCcw,
  ShieldAlert,
  Sparkles,
  X,
} from 'lucide-react';
import { formatMbToGb, formatPowerPlanLabel } from '../lib/format';
import type { SystemMetrics } from '../types';

interface OverviewPageProps {
  metrics: SystemMetrics | null;
  loading: boolean;
  trimming: boolean;
  snapshotCount: number;
  onRefresh: () => void;
  onTrimRam: () => void;
  onCloseApp: (processName: string) => void;
  onRestoreAll: () => void;
}

const RIOT_TITLES = [
  { id: 'valorant', name: 'Valorant', proc: 'VALORANT-Win64-Shipping.exe' },
  { id: 'league_of_legends', name: 'Liên Minh Huyền Thoại', proc: 'League of Legends.exe' },
  { id: 'teamfight_tactics', name: 'Đấu Trường Chân Lý (TFT)', proc: 'League of Legends.exe' },
] as const;

export function OverviewPage({
  metrics,
  loading,
  trimming,
  snapshotCount,
  onRefresh,
  onTrimRam,
  onCloseApp,
  onRestoreAll,
}: OverviewPageProps) {
  const [confirmingApp, setConfirmingApp] = useState<string | null>(null);
  const ramHigh = (metrics?.memoryUsagePercent ?? 0) >= 75;
  const auto = metrics?.automation;

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-bold tracking-tight text-white">Tổng quan hệ thống</h1>
          <p className="mt-1 text-sm text-slate-400">
            Theo dõi tài nguyên thời gian thực, dọn RAM tự động/thủ công và quản lý app nền gom nhóm.
          </p>
        </div>
        <div className="flex flex-wrap items-center gap-2">
          <button
            type="button"
            onClick={onTrimRam}
            disabled={trimming}
            aria-label="Dọn bộ nhớ RAM ngay"
            className="inline-flex min-h-[44px] items-center gap-2 rounded-lg bg-emerald-600 px-4 py-2 text-sm font-medium text-white shadow-sm transition-all duration-200 hover:bg-emerald-500 active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-60"
          >
            <Sparkles className={`h-4 w-4 ${trimming ? 'animate-spin' : ''}`} aria-hidden="true" />
            {trimming ? 'Đang dọn RAM...' : 'Dọn RAM ngay'}
          </button>
          <button
            type="button"
            onClick={onRefresh}
            aria-label="Làm mới thông số hệ thống"
            className="inline-flex min-h-[44px] items-center gap-2 rounded-lg border border-slate-700 bg-transparent px-4 py-2 text-sm font-medium text-slate-200 transition-all duration-200 hover:bg-slate-800/60"
          >
            <RefreshCw className={`h-4 w-4 ${loading ? 'animate-spin' : ''}`} aria-hidden="true" />
            Làm mới
          </button>
          <button
            type="button"
            onClick={onRestoreAll}
            disabled={snapshotCount === 0}
            className="inline-flex min-h-[44px] items-center gap-2 rounded-lg bg-blue-600 px-4 py-2 text-sm font-medium text-white shadow-sm transition-all duration-200 hover:bg-blue-500 active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-50"
          >
            <RotateCcw className="h-4 w-4" aria-hidden="true" />
            Khôi phục ({snapshotCount})
          </button>
        </div>
      </div>

      {auto && (
        <div className="flex flex-wrap items-center gap-2 text-xs">
          <span
            className={`rounded-full border px-2.5 py-1 font-semibold ${
              auto.settings.autoRamCleanEnabled
                ? 'border-emerald-500/20 bg-emerald-500/10 text-emerald-400'
                : 'border-slate-700 bg-slate-800/60 text-slate-400'
            }`}
          >
            Auto-RAM {auto.settings.autoRamCleanEnabled ? `≥${auto.settings.ramThresholdPercent}%` : 'Tắt'}
          </span>
          <span
            className={`rounded-full border px-2.5 py-1 font-semibold ${
              auto.autoBoostActive
                ? 'border-blue-500/30 bg-blue-500/15 text-blue-300'
                : auto.settings.autoBoostEnabled
                  ? 'border-emerald-500/20 bg-emerald-500/10 text-emerald-400'
                  : 'border-slate-700 bg-slate-800/60 text-slate-400'
            }`}
          >
            {auto.autoBoostActive
              ? `Auto-Boost đang bật (${auto.activeBoostGame ?? 'Game'})`
              : auto.settings.autoBoostEnabled
                ? 'Auto-Boost sẵn sàng'
                : 'Auto-Boost tắt'}
          </span>
          {auto.lastRamCleanUnix !== null && (
            <span className="rounded-full border border-slate-700 bg-slate-900/80 px-2.5 py-1 text-slate-300">
              Lần dọn gần nhất: giải phóng ~{auto.lastRamFreedMb} MB (Auto: {auto.totalAutoRamCleans})
            </span>
          )}
        </div>
      )}

      {!metrics && loading ? (
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-4">
          {[1, 2, 3, 4].map((i) => (
            <div
              key={i}
              className="h-28 animate-pulse rounded-xl border border-slate-800/80 bg-slate-900/60"
            />
          ))}
        </div>
      ) : (
        <div className="grid grid-cols-1 gap-4 sm:grid-cols-2 xl:grid-cols-4">
          <div className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md transition-all duration-200 hover:border-slate-700">
            <div className="flex items-center justify-between">
              <span className="text-xs font-medium text-slate-400">CPU hiện tại</span>
              <Cpu className="h-4 w-4 text-blue-400" aria-hidden="true" />
            </div>
            <p className="mt-3 text-3xl font-extrabold tracking-tight text-white">
              {metrics ? `${metrics.cpuUsagePercent.toFixed(1)}%` : '—'}
            </p>
            <p className="mt-1 text-xs text-slate-400">
              Power Plan: {formatPowerPlanLabel(metrics?.activePowerPlan ?? null)}
            </p>
          </div>

          <div
            className={`rounded-xl border p-5 backdrop-blur-md transition-all duration-200 ${
              ramHigh
                ? 'border-amber-500/40 bg-amber-500/5 hover:border-amber-400/60'
                : 'border-slate-800/80 bg-slate-900/60 hover:border-slate-700'
            }`}
          >
            <div className="flex items-center justify-between">
              <span className="text-xs font-medium text-slate-400">Bộ nhớ RAM</span>
              <MemoryStick
                className={`h-4 w-4 ${ramHigh ? 'text-amber-400' : 'text-emerald-400'}`}
                aria-hidden="true"
              />
            </div>
            <p
              className={`mt-3 text-3xl font-extrabold tracking-tight ${
                ramHigh ? 'text-amber-300' : 'text-white'
              }`}
            >
              {metrics ? `${metrics.memoryUsagePercent.toFixed(0)}%` : '—'}
            </p>
            <p className="mt-1 text-xs text-slate-400">
              {metrics
                ? `${formatMbToGb(metrics.usedMemoryMb)} / ${formatMbToGb(metrics.totalMemoryMb)}`
                : 'Đang tải...'}
            </p>
          </div>

          <div className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md transition-all duration-200 hover:border-slate-700">
            <div className="flex items-center justify-between">
              <span className="text-xs font-medium text-slate-400">Game Riot đang chạy</span>
              <Gamepad2 className="h-4 w-4 text-indigo-400" aria-hidden="true" />
            </div>
            <p className="mt-3 text-3xl font-extrabold tracking-tight text-white">
              {metrics ? metrics.activeGames.length : 0}
            </p>
            <p className="mt-1 text-xs text-slate-400">
              {metrics?.activeGames.length
                ? metrics.activeGames.map((g) => g.name).join(', ')
                : 'Chưa có trận nào đang mở'}
            </p>
          </div>

          <div className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md transition-all duration-200 hover:border-slate-700">
            <div className="flex items-center justify-between">
              <span className="text-xs font-medium text-slate-400">Quyền thực thi</span>
              <ShieldAlert className="h-4 w-4 text-amber-400" aria-hidden="true" />
            </div>
            <p className="mt-3 text-xl font-bold tracking-tight text-white">
              {metrics?.isElevated ? 'Administrator' : 'Standard User'}
            </p>
            <p className="mt-1 text-xs text-slate-400">
              {metrics?.isElevated
                ? 'Đủ quyền DNS, QoS DSCP & TCP Low-Latency'
                : 'Dọn RAM / Power Plan chạy bình thường'}
            </p>
          </div>
        </div>
      )}

      {metrics && metrics.memoryBreakdown.physicalTotalMb > 0 && (
        <section className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md">
          <div className="flex flex-wrap items-center justify-between gap-2">
            <div>
              <h2 className="text-lg font-semibold tracking-tight text-slate-100">
                Chi tiết Bộ nhớ (RAM vật lý · Virtual/Commit · Standby Cache)
              </h2>
              <p className="text-xs text-slate-400">
                Theo dõi trực tiếp như Mem Reduct nhưng gọn hơn — phát hiện sớm khi Commit Memory sắp đầy dù RAM vật lý còn dư.
              </p>
            </div>
            {metrics.memoryBreakdown.commitUsagePercent >= 85 && (
              <span className="inline-flex items-center gap-1 rounded-full border border-rose-500/30 bg-rose-500/10 px-2.5 py-0.5 text-xs font-semibold text-rose-400">
                <AlertTriangle className="h-3.5 w-3.5" aria-hidden="true" />
                Commit cao ({metrics.memoryBreakdown.commitUsagePercent.toFixed(0)}%)
              </span>
            )}
          </div>

          <div className="mt-4 space-y-4">
            <div>
              <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
                <span className="font-semibold text-white">RAM vật lý (Physical)</span>
                <span className="text-slate-300">
                  {formatMbToGb(metrics.memoryBreakdown.physicalUsedMb)} /{' '}
                  {formatMbToGb(metrics.memoryBreakdown.physicalTotalMb)} · Còn trống{' '}
                  <strong className="text-emerald-400">
                    {formatMbToGb(metrics.memoryBreakdown.physicalAvailableMb)}
                  </strong>{' '}
                  ({metrics.memoryBreakdown.physicalUsagePercent.toFixed(1)}%)
                </span>
              </div>
              <div className="mt-1.5 h-2.5 w-full overflow-hidden rounded-full bg-slate-800">
                <div
                  className={`h-full rounded-full transition-all duration-300 ${
                    metrics.memoryBreakdown.physicalUsagePercent >= 85
                      ? 'bg-rose-500'
                      : metrics.memoryBreakdown.physicalUsagePercent >= 75
                        ? 'bg-amber-500'
                        : 'bg-emerald-500'
                  }`}
                  style={{ width: `${Math.min(100, metrics.memoryBreakdown.physicalUsagePercent)}%` }}
                />
              </div>
            </div>

            <div>
              <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
                <span className="font-semibold text-white">Bộ nhớ ảo / Commit (Virtual)</span>
                <span className="text-slate-300">
                  {formatMbToGb(metrics.memoryBreakdown.commitTotalMb)} /{' '}
                  {formatMbToGb(metrics.memoryBreakdown.commitLimitMb)} · Còn trống{' '}
                  <strong
                    className={
                      metrics.memoryBreakdown.commitUsagePercent >= 85
                        ? 'text-rose-400'
                        : 'text-blue-300'
                    }
                  >
                    {formatMbToGb(metrics.memoryBreakdown.commitAvailableMb)}
                  </strong>{' '}
                  ({metrics.memoryBreakdown.commitUsagePercent.toFixed(1)}%)
                </span>
              </div>
              <div className="mt-1.5 h-2.5 w-full overflow-hidden rounded-full bg-slate-800">
                <div
                  className={`h-full rounded-full transition-all duration-300 ${
                    metrics.memoryBreakdown.commitUsagePercent >= 85
                      ? 'bg-rose-500'
                      : metrics.memoryBreakdown.commitUsagePercent >= 75
                        ? 'bg-amber-500'
                        : 'bg-blue-500'
                  }`}
                  style={{ width: `${Math.min(100, metrics.memoryBreakdown.commitUsagePercent)}%` }}
                />
              </div>
              {metrics.memoryBreakdown.commitUsagePercent >= 85 && (
                <p className="mt-2 rounded-lg border border-rose-500/20 bg-rose-500/10 px-3 py-2 text-xs text-rose-200">
                  Commit đang gần chạm trần ({metrics.memoryBreakdown.commitUsagePercent.toFixed(1)}%). Điều này dễ gây giật/crash game dù RAM vật lý chưa đầy — hãy đóng bớt app đa tiến trình nặng bên dưới (như Chrome/headless browser/Zalo).
                </p>
              )}
            </div>

            <div>
              <div className="flex flex-wrap items-center justify-between gap-2 text-xs">
                <span className="font-semibold text-white">Standby / System Cache</span>
                <span className="text-slate-300">
                  Đang giữ{' '}
                  <strong className="text-indigo-300">
                    {formatMbToGb(metrics.memoryBreakdown.standbyCacheMb)}
                  </strong>{' '}
                  (Windows tự nhường ngay khi game cần)
                </span>
              </div>
              <div className="mt-1.5 h-2.5 w-full overflow-hidden rounded-full bg-slate-800">
                <div
                  className="h-full rounded-full bg-indigo-500 transition-all duration-300"
                  style={{
                    width: `${Math.min(
                      100,
                      (metrics.memoryBreakdown.standbyCacheMb /
                        Math.max(1, metrics.memoryBreakdown.physicalTotalMb)) *
                        100,
                    )}%`,
                  }}
                />
              </div>
            </div>
          </div>
        </section>
      )}

      <section className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md">
        <h2 className="text-lg font-semibold tracking-tight text-slate-100">
          Trạng thái 3 tựa game Riot được bảo vệ
        </h2>
        <div className="mt-4 grid grid-cols-1 gap-3 md:grid-cols-3">
          {RIOT_TITLES.map((title) => {
            const running = metrics?.activeGames.find(
              (g) => g.processName.toLowerCase() === title.proc.toLowerCase(),
            );
            return (
              <div
                key={title.id}
                className="rounded-xl border border-slate-800/80 bg-slate-950/60 p-4 transition-all duration-200 hover:border-slate-700"
              >
                <div className="flex items-center justify-between gap-2">
                  <p className="text-sm font-semibold text-white">{title.name}</p>
                  <span
                    className={`rounded-full px-2.5 py-0.5 text-xs font-semibold ${
                      running
                        ? 'border border-emerald-500/20 bg-emerald-500/10 text-emerald-400'
                        : 'border border-slate-700 bg-slate-800/60 text-slate-300'
                    }`}
                  >
                    {running ? 'Đang chạy' : 'Đã đóng'}
                  </span>
                </div>
                <p className="mt-1.5 truncate font-mono text-xs text-slate-400">{title.proc}</p>
                {running && (
                  <p className="mt-2 text-xs text-emerald-300">
                    RAM: {formatMbToGb(running.memoryMb)} · CPU: {running.cpuPercent.toFixed(1)}%
                  </p>
                )}
              </div>
            );
          })}
        </div>
      </section>

      <section className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md">
        <h2 className="text-lg font-semibold tracking-tight text-slate-100">
          App nền ngốn RAM (đã gom nhóm theo tên file — loại trừ Vanguard)
        </h2>
        <p className="mt-1 text-xs text-slate-400">
          Các app đa tiến trình (Chrome, Zalo, Claude, headless browser) được cộng dồn RAM để thấy đúng app đang chiếm bộ nhớ.
        </p>
        {!metrics && loading ? (
          <div className="mt-4 space-y-2">
            {[1, 2, 3].map((i) => (
              <div key={i} className="h-10 animate-pulse rounded-lg bg-slate-800/60" />
            ))}
          </div>
        ) : !metrics || metrics.backgroundHogs.length === 0 ? (
          <p className="mt-4 rounded-xl border border-dashed border-slate-700/80 p-6 text-center text-sm text-slate-400">
            Hệ thống gọn nhẹ — chưa phát hiện nhóm app nền nào vượt ngưỡng 150 MB RAM.
          </p>
        ) : (
          <div className="mt-4 overflow-x-auto">
            <table className="w-full text-left text-sm">
              <thead>
                <tr className="border-b border-slate-800/80 text-xs text-slate-400">
                  <th className="pb-2.5 font-medium">Ứng dụng</th>
                  <th className="pb-2.5 font-medium">Số tiến trình</th>
                  <th className="pb-2.5 font-medium">Tổng RAM</th>
                  <th className="pb-2.5 font-medium">Ghi chú</th>
                  <th className="pb-2.5 text-right font-medium">Hành động</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-800/60">
                {metrics.backgroundHogs.map((proc) => {
                  const isConfirming = confirmingApp === proc.name;
                  return (
                    <tr key={proc.name} className="text-slate-300">
                      <td className="py-2.5 font-mono text-xs text-slate-100">{proc.name}</td>
                      <td className="py-2.5 text-xs">
                        <span className="rounded-full border border-slate-700 bg-slate-800/80 px-2 py-0.5 font-mono text-slate-200">
                          ×{proc.processCount}
                        </span>
                      </td>
                      <td className="py-2.5 text-xs font-medium text-white">
                        {formatMbToGb(proc.memoryMb)}
                      </td>
                      <td className="py-2.5">
                        {proc.gpuAccelHint ? (
                          <span className="rounded-full border border-amber-500/20 bg-amber-500/10 px-2.5 py-0.5 text-xs font-semibold text-amber-400">
                            App nền / GPU Accel
                          </span>
                        ) : (
                          <span className="text-xs text-slate-400">Chiếm RAM cao</span>
                        )}
                      </td>
                      <td className="py-2.5 text-right">
                        {isConfirming ? (
                          <div className="inline-flex items-center gap-1.5">
                            <button
                              type="button"
                              onClick={() => {
                                setConfirmingApp(null);
                                onCloseApp(proc.name);
                              }}
                              aria-label={`Xác nhận đóng ${proc.name}`}
                              className="inline-flex min-h-[36px] items-center rounded-lg bg-rose-600 px-3 py-1.5 text-xs font-semibold text-white transition-all hover:bg-rose-500"
                            >
                              Xác nhận?
                            </button>
                            <button
                              type="button"
                              onClick={() => setConfirmingApp(null)}
                              aria-label={`Hủy đóng ${proc.name}`}
                              className="inline-flex min-h-[36px] min-w-[36px] items-center justify-center rounded-lg border border-slate-700 text-slate-300 hover:bg-slate-800"
                            >
                              <X className="h-3.5 w-3.5" aria-hidden="true" />
                            </button>
                          </div>
                        ) : (
                          <button
                            type="button"
                            onClick={() => setConfirmingApp(proc.name)}
                            aria-label={`Đóng nhóm tiến trình ${proc.name}`}
                            className="inline-flex min-h-[36px] items-center rounded-lg border border-slate-700 bg-transparent px-3 py-1.5 text-xs font-medium text-slate-200 transition-all hover:border-rose-500/50 hover:bg-rose-500/10 hover:text-rose-300"
                          >
                            Đóng
                          </button>
                        )}
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        )}
      </section>
    </div>
  );
}
