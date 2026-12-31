import { AlertTriangle, CheckCircle2, Cpu, MonitorCog, Sparkles } from 'lucide-react';
import { isRefreshRateSuboptimal } from '../lib/format';
import type { GameId, GraphicsOverview, GraphicsPreset } from '../types';

interface GraphicsPageProps {
  overview: GraphicsOverview | null;
  loading: boolean;
  onToggleGameMode: (enabled: boolean) => void;
  onToggleTransparency: (enabled: boolean) => void;
  onApplyPreset: (game: GameId, preset: GraphicsPreset) => void;
  onApplyHighPerfGpu: (game: GameId) => void;
}

const PRESET_LABELS: Array<{ id: GraphicsPreset; label: string; desc: string }> = [
  { id: 'competitive_fps', label: 'Competitive FPS', desc: 'Tắt bóng & hiệu ứng thừa, tối đa FPS ổn định' },
  { id: 'balanced', label: 'Balanced', desc: 'Cân bằng độ nét nhân vật và FPS mượt' },
  { id: 'quality', label: 'Quality', desc: 'Ưu tiên hình ảnh đẹp, vẫn tắt V-Sync' },
];

export function GraphicsPage({
  overview,
  loading,
  onToggleGameMode,
  onToggleTransparency,
  onApplyPreset,
  onApplyHighPerfGpu,
}: GraphicsPageProps) {
  return (
    <div className="space-y-6">
      <div>
        <h1 className="text-2xl font-bold tracking-tight text-white">Tối ưu Đồ họa Game</h1>
        <p className="mt-1 text-sm text-slate-400">
          Kiểm tra GPU, gán GPU rời hiệu năng cao, cảnh báo tần số quét màn hình và preset an toàn cho LoL/TFT & Valorant.
        </p>
      </div>

      <section className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md">
        <h2 className="text-lg font-semibold tracking-tight text-slate-100">
          Card đồ họa & Tần số quét màn hình (Refresh Rate)
        </h2>

        {loading && !overview ? (
          <div className="mt-4 h-24 animate-pulse rounded-xl bg-slate-800/60" />
        ) : !overview || overview.gpus.length === 0 ? (
          <p className="mt-4 rounded-xl border border-dashed border-slate-700/80 p-6 text-center text-sm text-slate-400">
            Chưa đọc được thông tin GPU từ Windows CIM.
          </p>
        ) : (
          <div className="mt-4 space-y-3">
            {overview.gpus.map((gpu) => {
              const lowHz = isRefreshRateSuboptimal(gpu.refreshRateHz, gpu.maxRefreshRateHz);
              return (
                <div
                  key={`${gpu.name}-${gpu.driverVersion}`}
                  className="rounded-xl border border-slate-800/80 bg-slate-950/60 p-4"
                >
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex items-center gap-3">
                      <MonitorCog className="h-5 w-5 text-blue-400" aria-hidden="true" />
                      <div>
                        <p className="text-sm font-semibold text-white">{gpu.name}</p>
                        <p className="text-xs text-slate-400">
                          {gpu.vendor} · Driver {gpu.driverVersion}
                          {gpu.resolution ? ` · ${gpu.resolution}` : ''}
                        </p>
                      </div>
                    </div>
                    <span className="rounded-full border border-slate-700 bg-slate-800/70 px-3 py-1 text-xs font-semibold text-slate-200">
                      {gpu.refreshRateHz ? `${gpu.refreshRateHz} Hz` : 'Hz: —'}
                      {gpu.maxRefreshRateHz ? ` / max ${gpu.maxRefreshRateHz} Hz` : ''}
                    </span>
                  </div>

                  {lowHz && (
                    <div className="mt-3 flex items-start gap-2 rounded-lg border border-amber-500/30 bg-amber-500/10 p-3 text-xs text-amber-300">
                      <AlertTriangle className="mt-0.5 h-4 w-4 shrink-0" aria-hidden="true" />
                      <span>
                        Màn hình đang chạy <strong>{gpu.refreshRateHz} Hz</strong> nhưng hỗ trợ tới{' '}
                        <strong>{gpu.maxRefreshRateHz} Hz</strong>! Hãy mở Windows Display Settings → Advanced Display để tăng tần số quét.
                      </span>
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        )}
      </section>

      <section className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md">
        <div className="flex items-center gap-2">
          <Cpu className="h-5 w-5 text-emerald-400" aria-hidden="true" />
          <h2 className="text-lg font-semibold tracking-tight text-slate-100">
            Gán GPU rời hiệu năng cao (High Performance GPU)
          </h2>
        </div>
        <p className="mt-1 text-xs text-slate-400">
          Rất hữu ích cho laptop 2 card (iGPU + NVIDIA/AMD): ép Windows dùng GPU rời khi chạy game Riot.
        </p>

        <div className="mt-4 grid grid-cols-1 gap-4 md:grid-cols-2">
          {(
            [
              {
                id: 'valorant' as GameId,
                label: 'Valorant',
                found: overview?.valorantExeFound ?? false,
                highPerf: overview?.valorantGpuHighPerf ?? false,
              },
              {
                id: 'league_of_legends' as GameId,
                label: 'LoL / TFT',
                found: overview?.leagueExeFound ?? false,
                highPerf: overview?.leagueGpuHighPerf ?? false,
              },
            ] as const
          ).map((g) => (
            <div
              key={g.id}
              className="flex flex-wrap items-center justify-between gap-3 rounded-xl border border-slate-800/80 bg-slate-950/60 p-4"
            >
              <div>
                <p className="text-sm font-semibold text-white">{g.label}</p>
                <span
                  className={`mt-1 inline-block rounded-full border px-2.5 py-0.5 text-xs font-semibold ${
                    !g.found
                      ? 'border-slate-700 bg-slate-800/70 text-slate-400'
                      : g.highPerf
                        ? 'border-emerald-500/20 bg-emerald-500/10 text-emerald-400'
                        : 'border-amber-500/20 bg-amber-500/10 text-amber-400'
                  }`}
                >
                  {!g.found ? 'Chưa tìm thấy .exe' : g.highPerf ? 'Đã gán GPU rời' : 'Chưa gán'}
                </span>
              </div>
              <button
                type="button"
                disabled={!g.found}
                onClick={() => onApplyHighPerfGpu(g.id)}
                className="inline-flex min-h-[44px] items-center rounded-lg bg-blue-600 px-4 py-2 text-xs font-semibold text-white transition-all hover:bg-blue-500 disabled:cursor-not-allowed disabled:opacity-50"
              >
                {g.highPerf ? 'Áp dụng lại' : 'Gán GPU rời'}
              </button>
            </div>
          ))}
        </div>
      </section>

      <section className="grid grid-cols-1 gap-4 md:grid-cols-3">
        <div className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md">
          <p className="text-sm font-semibold text-white">Windows Game Mode</p>
          <p className="mt-1 text-xs text-slate-400">Ưu tiên tài nguyên CPU/GPU khi chơi.</p>
          <button
            type="button"
            onClick={() => onToggleGameMode(!(overview?.gameModeEnabled ?? false))}
            className={`mt-4 inline-flex min-h-[44px] w-full items-center justify-center rounded-lg px-3 py-2 text-sm font-medium transition-all duration-200 ${
              overview?.gameModeEnabled
                ? 'border border-emerald-500/30 bg-emerald-600/20 text-emerald-300 hover:bg-emerald-600/30'
                : 'border border-slate-700 text-slate-300 hover:bg-slate-800/60'
            }`}
          >
            {overview?.gameModeEnabled ? 'Đang BẬT — Bấm để tắt' : 'Đang TẮT — Bấm để bật'}
          </button>
        </div>

        <div className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md">
          <p className="text-sm font-semibold text-white">Hiệu ứng trong suốt Windows</p>
          <p className="mt-1 text-xs text-slate-400">Tắt giúp giảm tải GPU/DWM trên máy yếu.</p>
          <button
            type="button"
            onClick={() => onToggleTransparency(!(overview?.transparencyEnabled ?? true))}
            className={`mt-4 inline-flex min-h-[44px] w-full items-center justify-center rounded-lg px-3 py-2 text-sm font-medium transition-all duration-200 ${
              overview?.transparencyEnabled === false
                ? 'border border-blue-500/30 bg-blue-600/20 text-blue-300 hover:bg-blue-600/30'
                : 'border border-slate-700 text-slate-300 hover:bg-slate-800/60'
            }`}
          >
            {overview?.transparencyEnabled === false ? 'Đã tắt (tối ưu) — Bật lại' : 'Đang bật — Tắt để tối ưu'}
          </button>
        </div>

        <div className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md">
          <p className="text-sm font-semibold text-white">HAGS (GPU Scheduling)</p>
          <p className="mt-1 text-xs text-slate-400">Chế độ chỉ đọc (đổi cần khởi động lại máy).</p>
          <div className="mt-4 flex min-h-[44px] items-center justify-center rounded-lg border border-slate-800 bg-slate-950/60 px-3 py-2 text-sm font-medium">
            {overview?.hagsEnabled === true ? (
              <span className="inline-flex items-center gap-1.5 text-emerald-400">
                <CheckCircle2 className="h-4 w-4" aria-hidden="true" />
                Đang BẬT
              </span>
            ) : overview?.hagsEnabled === false ? (
              <span className="text-amber-400">Đang TẮT (gợi ý bật trong Graphics Settings)</span>
            ) : (
              <span className="text-slate-400">Không xác định</span>
            )}
          </div>
        </div>
      </section>

      <section className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="text-lg font-semibold tracking-tight text-slate-100">
              Preset cấu hình đồ họa hợp lệ (backup bản gốc tự động)
            </h2>
            <p className="mt-1 text-xs text-slate-400">
              Chỉ chỉnh các key đồ họa chuẩn có sẵn trong menu game; app sẽ từ chối sửa nếu game đang mở.
            </p>
          </div>
          <span className="inline-flex items-center gap-1 rounded-full border border-emerald-500/20 bg-emerald-500/10 px-2.5 py-0.5 text-xs font-semibold text-emerald-400">
            <Sparkles className="h-3.5 w-3.5" aria-hidden="true" />
            Không ReShade / Không hook
          </span>
        </div>

        <div className="mt-4 grid grid-cols-1 gap-4 lg:grid-cols-2">
          {(
            [
              {
                id: 'valorant' as GameId,
                title: 'Valorant (GameUserSettings.ini)',
                found: overview?.valorantConfigFound ?? false,
              },
              {
                id: 'league_of_legends' as GameId,
                title: 'LoL / TFT (game.cfg)',
                found: overview?.leagueConfigFound ?? false,
              },
            ] as const
          ).map((game) => (
            <div
              key={game.id}
              className="rounded-xl border border-slate-800/80 bg-slate-950/60 p-4"
            >
              <div className="flex items-center justify-between gap-2">
                <p className="text-sm font-semibold text-white">{game.title}</p>
                <span
                  className={`rounded-full border px-2.5 py-0.5 text-xs font-semibold ${
                    game.found
                      ? 'border-emerald-500/20 bg-emerald-500/10 text-emerald-400'
                      : 'border-slate-700 bg-slate-800/70 text-slate-400'
                  }`}
                >
                  {game.found ? 'Tìm thấy file' : 'Chưa tìm thấy'}
                </span>
              </div>
              <div className="mt-3 grid grid-cols-1 gap-2 sm:grid-cols-3">
                {PRESET_LABELS.map((preset) => (
                  <button
                    key={preset.id}
                    type="button"
                    onClick={() => onApplyPreset(game.id, preset.id)}
                    className="flex min-h-[44px] flex-col items-start rounded-lg border border-slate-700 bg-transparent p-2.5 text-left transition-all duration-200 hover:border-blue-500/60 hover:bg-blue-600/10"
                  >
                    <span className="text-xs font-semibold text-white">{preset.label}</span>
                    <span className="mt-0.5 text-[11px] leading-snug text-slate-400">{preset.desc}</span>
                  </button>
                ))}
              </div>
            </div>
          ))}
        </div>
      </section>
    </div>
  );
}
