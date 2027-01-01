import { useState, type ReactNode } from 'react';
import { RefreshCw, RotateCcw, Search, Sparkles, X } from 'lucide-react';
import {
  Badge,
  Button,
  Empty,
  LineChart,
  Notice,
  PageHeader,
  Section,
  Switch,
  Table,
} from '../components/ui';
import { formatMbToGb, formatPowerPlanLabel } from '../lib/format';
import { HISTORY_SLOTS, type GameScan, type MetricSample, type SystemMetrics } from '../types';

interface OverviewPageProps {
  metrics: SystemMetrics | null;
  history: MetricSample[];
  gameScan: GameScan | null;
  scanningGames: boolean;
  showGameNews: boolean;
  onDismissGameNews: () => void;
  onScanGames: () => void;
  onTuneGame: () => void;
  onGameBoost: (name: string, enabled: boolean) => void;
  adminAction: ReactNode;
  loading: boolean;
  trimming: boolean;
  snapshotCount: number;
  onRefresh: () => void;
  onTrimRam: () => void;
  onCloseApp: (processName: string) => void;
  onRestoreAll: () => void;
}

const SOURCE_NAMES = {
  riot: 'Riot',
  steam: 'Steam',
  epic: 'Epic Games',
  windows: 'Windows nhận diện',
} as const;

const CPU_COLOR = '#d4d4d8';
const RAM_COLOR = 'var(--color-brand-hover)';

function usageText(percent: number): string {
  if (percent >= 85) return 'text-bad';
  if (percent >= 75) return 'text-warn';
  return 'text-ink';
}

/** Greets a new user with what was found, and later announces freshly installed games. */
function GameNews({ scan, onDismiss }: { scan: GameScan; onDismiss: () => void }) {
  const names = scan.firstScan ? scan.games.map((g) => g.name) : scan.newGames;
  const tunable = scan.games.some((g) => g.riotId !== null && names.includes(g.name));

  return (
    <div role="status" className="flex items-start gap-4 rounded-lg bg-brand p-5 text-white">
      <div className="min-w-0 flex-1">
        <p className="font-display text-xl leading-tight font-semibold">
          {scan.firstScan
            ? names.length > 0
              ? `Tìm thấy ${names.length} game trong máy`
              : 'Chưa thấy game nào trong máy'
            : `Có ${names.length} game mới cài`}
        </p>
        <p className="mt-1">
          {names.length > 0
            ? names.join(', ')
            : 'Khi bạn cài game từ Riot, Steam hoặc Epic, app sẽ tự nhận ra.'}
        </p>
        {tunable && (
          <p className="mt-1 text-[13px]">Game Riot chỉnh được thêm đồ họa ngay trong app.</p>
        )}
      </div>
      <button
        type="button"
        onClick={onDismiss}
        aria-label="Đóng"
        className="-m-1 flex h-9 w-9 shrink-0 items-center justify-center rounded-md hover:bg-brand-deep focus-visible:outline-white"
      >
        <X className="h-4 w-4" aria-hidden="true" />
      </button>
    </div>
  );
}

/** The whole of physical RAM as one bar: in use, reclaimable cache, free, and the auto-clean mark. */
function MemoryMap({ metrics }: { metrics: SystemMetrics }) {
  const mem = metrics.memoryBreakdown;
  const settings = metrics.automation.settings;
  const total = Math.max(1, mem.physicalTotalMb);
  const cache = Math.min(mem.standbyCacheMb, mem.physicalAvailableMb);
  const free = Math.max(0, mem.physicalAvailableMb - cache);
  // Mirrors automation.rs: in a match, smart cooldown waits until less than 1 GB is free.
  const inMatch = settings.inGameSmartCooldown && metrics.activeGames.length > 0;
  const threshold = inMatch
    ? Math.max(0, Math.floor((1 - 1024 / total) * 100))
    : settings.ramThresholdPercent;

  const parts = [
    { label: 'Đang dùng', mb: mem.physicalUsedMb, color: 'bg-brand' },
    { label: 'Cache, Windows tự nhường khi game cần', mb: cache, color: 'bg-[#8a9cd6]' },
    { label: 'Trống', mb: free, color: 'bg-line' },
  ];

  return (
    <div>
      <div className="relative pt-6">
        {settings.autoRamCleanEnabled && (
          <div
            className="absolute top-0 bottom-0 z-10 border-l-2 border-ink"
            style={{ left: `${threshold}%` }}
          >
            <span className="absolute top-0 right-2 text-xs leading-none whitespace-nowrap text-ink">
              {inMatch ? 'Trong trận, chỉ dọn từ' : 'Tự dọn từ'} {threshold}%
            </span>
          </div>
        )}
        <div className="flex h-11 gap-0.5 overflow-hidden rounded-md">
          {parts.map((p) => (
            <div
              key={p.label}
              className={`${p.color} transition-[width] duration-300`}
              style={{ width: `${(p.mb / total) * 100}%` }}
            />
          ))}
        </div>
      </div>
      <ul className="mt-3 flex flex-wrap gap-x-6 gap-y-1.5 text-[13px]">
        {parts.map((p) => (
          <li key={p.label} className="flex items-baseline gap-2">
            <span className={`h-3 w-3 self-center rounded-sm ${p.color}`} aria-hidden="true" />
            <span className="text-mute">{p.label}</span>
            <span className="num">{formatMbToGb(p.mb)}</span>
          </li>
        ))}
      </ul>
    </div>
  );
}

function CommitBar({ metrics }: { metrics: SystemMetrics }) {
  const mem = metrics.memoryBreakdown;
  const pct = mem.commitUsagePercent;
  const high = pct >= 85;

  return (
    <div className="mt-5 border-t border-line pt-4">
      <div className="flex flex-wrap items-baseline justify-between gap-x-4 gap-y-1">
        <p>
          <span className="font-semibold">Bộ nhớ ảo (Commit)</span>{' '}
          <span className="text-mute">còn trống {formatMbToGb(mem.commitAvailableMb)}</span>
        </p>
        <p className="num">
          <span className={`mr-3 ${usageText(pct)}`}>{pct.toFixed(1)}%</span>
          <span className="text-mute">
            {formatMbToGb(mem.commitTotalMb)} / {formatMbToGb(mem.commitLimitMb)}
          </span>
        </p>
      </div>
      <div className="mt-2 h-2 overflow-hidden rounded-full bg-line">
        <div
          className={`h-full transition-[width] duration-300 ${
            high ? 'bg-bad' : pct >= 75 ? 'bg-warn' : 'bg-brand'
          }`}
          style={{ width: `${Math.min(100, pct)}%` }}
        />
      </div>
      {high && (
        <div className="mt-3">
          <Notice tone="bad">
            Commit gần chạm trần, game dễ giật hoặc crash dù RAM vật lý chưa đầy. Hãy đóng bớt app
            nặng trong danh sách bên dưới.
          </Notice>
        </div>
      )}
    </div>
  );
}

export function OverviewPage({
  metrics,
  history,
  loading,
  trimming,
  snapshotCount,
  onRefresh,
  onTrimRam,
  onCloseApp,
  onRestoreAll,
  adminAction,
  gameScan,
  scanningGames,
  showGameNews,
  onDismissGameNews,
  onScanGames,
  onTuneGame,
  onGameBoost,
}: OverviewPageProps) {
  const [confirmingApp, setConfirmingApp] = useState<string | null>(null);
  const auto = metrics?.automation;
  const hogs = metrics?.backgroundHogs ?? [];
  const biggestHog = Math.max(1, ...hogs.map((h) => h.memoryMb));

  const facts = [
    {
      label: 'Nguồn điện',
      value: metrics ? formatPowerPlanLabel(metrics.activePowerPlan) : '—',
    },
    {
      label: 'Auto-Boost',
      value: !auto
        ? '—'
        : auto.autoBoostActive
          ? `Đang bật cho ${auto.activeBoostGame ?? 'game'}`
          : auto.settings.autoBoostEnabled
            ? 'Sẵn sàng, chờ vào game'
            : 'Đang tắt',
    },
    {
      label: 'Quyền chạy',
      value: !metrics ? '—' : metrics.isElevated ? 'Administrator' : 'Người dùng thường',
      note: !metrics
        ? undefined
        : metrics.isElevated
          ? 'Đủ quyền đổi DNS, QoS và TCP'
          : 'Đổi DNS, QoS, TCP cần quyền Admin',
    },
    {
      label: 'Lần dọn RAM gần nhất',
      value:
        !auto || auto.lastRamCleanUnix === null
          ? 'Chưa dọn lần nào'
          : `Giải phóng ~${auto.lastRamFreedMb} MB`,
      note: auto ? `Đã tự dọn ${auto.totalAutoRamCleans} lần` : undefined,
    },
  ];

  return (
    <div className="space-y-5">
      <PageHeader title="Tổng quan" note="Tình trạng máy lúc này, cập nhật mỗi 5 giây.">
        {adminAction}
        <Button onClick={onRefresh} aria-label="Làm mới thông số hệ thống">
          <RefreshCw className={`h-4 w-4 ${loading ? 'animate-spin' : ''}`} aria-hidden="true" />
          Làm mới
        </Button>
        <Button onClick={onRestoreAll} disabled={snapshotCount === 0}>
          <RotateCcw className="h-4 w-4" aria-hidden="true" />
          Khôi phục ({snapshotCount})
        </Button>
      </PageHeader>

      {gameScan && showGameNews && <GameNews scan={gameScan} onDismiss={onDismissGameNews} />}

      {!metrics && loading ? (
        <div className="h-[380px] animate-pulse rounded-lg bg-panel" />
      ) : (
        <section aria-label="Bộ nhớ và CPU" className="rounded-lg bg-panel p-5">
          <div className="grid gap-x-10 gap-y-5 min-[860px]:grid-cols-[auto_minmax(0,1fr)]">
            <div>
              <p className="font-semibold">RAM đang dùng</p>
              <p
                className={`num text-[88px] leading-[0.95] font-bold ${usageText(metrics?.memoryUsagePercent ?? 0)}`}
              >
                {metrics ? (
                  <>
                    {metrics.memoryUsagePercent.toFixed(0)}
                    <span className="text-4xl">%</span>
                  </>
                ) : (
                  '—'
                )}
              </p>
              <p className="text-mute">
                {metrics
                  ? `${formatMbToGb(metrics.usedMemoryMb)} trên ${formatMbToGb(metrics.totalMemoryMb)}`
                  : 'Chưa đọc được số liệu'}
              </p>
              <Button
                variant="primary"
                size="lg"
                onClick={onTrimRam}
                disabled={trimming}
                className="mt-4 w-full"
              >
                <Sparkles
                  className={`h-5 w-5 ${trimming ? 'animate-spin' : ''}`}
                  aria-hidden="true"
                />
                {trimming ? 'Đang dọn RAM...' : 'Dọn RAM ngay'}
              </Button>
            </div>

            <div className="flex min-w-0 flex-col">
              <div className="flex flex-wrap items-baseline justify-between gap-x-5 gap-y-1">
                <p className="text-[13px] text-mute">Các lần đo gần nhất</p>
                <p className="flex gap-5">
                  <span>
                    <span className="text-brand-soft">RAM</span>{' '}
                    <span className="num font-semibold">
                      {metrics ? `${metrics.memoryUsagePercent.toFixed(0)}%` : '—'}
                    </span>
                  </span>
                  <span>
                    <span style={{ color: CPU_COLOR }}>CPU</span>{' '}
                    <span className="num font-semibold">
                      {metrics ? `${metrics.cpuUsagePercent.toFixed(1)}%` : '—'}
                    </span>
                  </span>
                </p>
              </div>
              <div className="mt-2 flex min-h-36 flex-1 gap-3">
                <LineChart
                  className="h-full min-w-0 flex-1"
                  label="Biểu đồ mức dùng RAM và CPU gần đây"
                  max={100}
                  slots={Math.min(HISTORY_SLOTS, Math.max(12, history.length))}
                  series={[
                    { values: history.map((h) => h.ram), color: RAM_COLOR, fill: true },
                    { values: history.map((h) => h.cpu), color: CPU_COLOR },
                  ]}
                />
                <div
                  className="num -my-2 flex flex-col justify-between text-right text-xs text-mute"
                  aria-hidden="true"
                >
                  <span>100%</span>
                  <span>50%</span>
                  <span>0%</span>
                </div>
              </div>
            </div>
          </div>

          {metrics && metrics.memoryBreakdown.physicalTotalMb > 0 && (
            <div className="mt-5">
              <MemoryMap metrics={metrics} />
              <CommitBar metrics={metrics} />
            </div>
          )}
        </section>
      )}

      <dl className="grid grid-cols-2 gap-x-6 gap-y-4 px-5 py-1 min-[1080px]:grid-cols-4">
        {facts.map((f) => (
          <div key={f.label} className="min-w-0">
            <dt className="text-[13px] text-mute">{f.label}</dt>
            <dd className="font-semibold">{f.value}</dd>
            {f.note && <dd className="text-[13px] text-mute">{f.note}</dd>}
          </div>
        ))}
      </dl>

      <Section
        title="Game trong máy"
        note="App tự tăng tốc khi bạn mở các game này và hoàn tác khi thoát. Game mới cài sẽ được thêm tự động."
        actions={
          <Button onClick={onScanGames} disabled={scanningGames}>
            <Search
              className={`h-4 w-4 ${scanningGames ? 'animate-pulse' : ''}`}
              aria-hidden="true"
            />
            {scanningGames ? 'Đang quét...' : 'Quét lại'}
          </Button>
        }
      >
        {!gameScan ? (
          <div className="h-24 animate-pulse rounded-md bg-raised" />
        ) : gameScan.games.length === 0 ? (
          <Empty>Chưa thấy game nào. Cài xong game mới thì bấm Quét lại.</Empty>
        ) : (
          <ul>
            {gameScan.games.map((game) => {
              const running = metrics?.activeGames.find((g) => g.name === game.name);
              return (
                <li
                  key={game.installDir}
                  className="flex flex-wrap items-center justify-between gap-x-6 gap-y-1 border-t border-line py-2.5 first:border-t-0 first:pt-0 last:pb-0"
                >
                  <div className="min-w-0">
                    <div className="flex flex-wrap items-center gap-2">
                      <p className="font-semibold">{game.name}</p>
                      {running && <Badge tone="ok">Đang chạy</Badge>}
                    </div>
                    <p className="text-[13px] text-mute">
                      {SOURCE_NAMES[game.source]}
                      {running &&
                        `, RAM ${formatMbToGb(running.memoryMb)}, CPU ${running.cpuPercent.toFixed(1)}%`}
                    </p>
                  </div>
                  {game.riotId ? (
                    <Button size="sm" onClick={onTuneGame} aria-label={`Chỉnh đồ họa ${game.name}`}>
                      Chỉnh đồ họa
                    </Button>
                  ) : (
                    <div className="flex items-center gap-3">
                      <span
                        className={`text-[13px] font-semibold ${game.boost ? 'text-ok' : 'text-mute'}`}
                      >
                        {game.boost ? 'Tự tăng tốc' : 'Không tăng tốc'}
                      </span>
                      <Switch
                        label={`Tự tăng tốc khi chơi ${game.name}`}
                        checked={game.boost}
                        onChange={(enabled) => onGameBoost(game.name, enabled)}
                      />
                    </div>
                  )}
                </li>
              );
            })}
          </ul>
        )}
      </Section>

      <Section
        title="App nền ngốn RAM"
        note="App có nhiều tiến trình như Chrome hay Zalo được cộng dồn thành một dòng. Anti-cheat và tiến trình hệ thống không bao giờ nằm trong danh sách này."
      >
        {!metrics && loading ? (
          <div className="h-32 animate-pulse rounded-md bg-raised" />
        ) : hogs.length === 0 ? (
          <Empty>Máy đang gọn nhẹ, chưa có app nền nào vượt 150 MB RAM.</Empty>
        ) : (
          <Table head={['Ứng dụng', 'Tổng RAM', 'Tiến trình', 'Ghi chú', '']}>
            {hogs.map((proc) => (
              <tr key={proc.name}>
                <td className="font-semibold break-all">{proc.name}</td>
                <td className="w-[32%]">
                  <div className="flex items-center gap-3">
                    <span className="num w-14 shrink-0">{formatMbToGb(proc.memoryMb)}</span>
                    <span className="h-2 min-w-16 flex-1" aria-hidden="true">
                      <span
                        className="block h-full rounded-full bg-brand"
                        style={{ width: `${(proc.memoryMb / biggestHog) * 100}%` }}
                      />
                    </span>
                  </div>
                </td>
                <td className="num">{proc.processCount}</td>
                <td className="text-mute">
                  {proc.gpuAccelHint ? 'App nền, có thể dùng GPU' : 'Chiếm RAM cao'}
                </td>
                <td className="text-right whitespace-nowrap">
                  {confirmingApp === proc.name ? (
                    <span className="inline-flex items-center gap-2">
                      <span className="text-[13px] text-warn">Mất phần chưa lưu</span>
                      <Button
                        size="sm"
                        onClick={() => setConfirmingApp(null)}
                        aria-label={`Hủy đóng ${proc.name}`}
                      >
                        Hủy
                      </Button>
                      <Button
                        size="sm"
                        variant="danger"
                        aria-label={`Xác nhận đóng ${proc.name}`}
                        onClick={() => {
                          setConfirmingApp(null);
                          onCloseApp(proc.name);
                        }}
                      >
                        Đóng app
                      </Button>
                    </span>
                  ) : (
                    <Button
                      size="sm"
                      onClick={() => setConfirmingApp(proc.name)}
                      aria-label={`Đóng ${proc.name}`}
                    >
                      Đóng
                    </Button>
                  )}
                </td>
              </tr>
            ))}
          </Table>
        )}
      </Section>
    </div>
  );
}
