import { useState, type ReactNode } from 'react';
import { RefreshCw, RotateCcw, Sparkles } from 'lucide-react';
import {
  Badge,
  Button,
  Empty,
  LineChart,
  Notice,
  PageHeader,
  Section,
  Table,
} from '../components/ui';
import { formatMbToGb, formatPowerPlanLabel } from '../lib/format';
import { HISTORY_SLOTS, type MetricSample, type SystemMetrics } from '../types';

interface OverviewPageProps {
  metrics: SystemMetrics | null;
  history: MetricSample[];
  adminAction: ReactNode;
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
  { id: 'teamfight_tactics', name: 'Đấu Trường Chân Lý (TFT)', proc: 'TFTClient-Win64-Shipping.exe' },
  { id: 'league_of_legends', name: 'Liên Minh Huyền Thoại', proc: 'League of Legends.exe' },
] as const;

const CPU_COLOR = '#d4d4d8';
const RAM_COLOR = 'var(--color-brand-hover)';

function usageText(percent: number): string {
  if (percent >= 85) return 'text-bad';
  if (percent >= 75) return 'text-warn';
  return 'text-ink';
}

/** The whole of physical RAM as one bar: in use, reclaimable cache, free, and the auto-clean mark. */
function MemoryMap({ metrics }: { metrics: SystemMetrics }) {
  const mem = metrics.memoryBreakdown;
  const settings = metrics.automation.settings;
  const total = Math.max(1, mem.physicalTotalMb);
  const cache = Math.min(mem.standbyCacheMb, mem.physicalAvailableMb);
  const free = Math.max(0, mem.physicalAvailableMb - cache);
  // Mirrors automation.rs: in a match, smart cooldown never cleans below 80%.
  const threshold =
    settings.inGameSmartCooldown && metrics.activeGames.length > 0
      ? Math.max(80, settings.ramThresholdPercent)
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
              Tự dọn từ {threshold}%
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

      <Section title="Game Riot">
        <ul>
          {RIOT_TITLES.map((title) => {
            const running = metrics?.activeGames.find((g) => g.id === title.id);
            return (
              <li
                key={title.id}
                className="flex flex-wrap items-center justify-between gap-x-6 gap-y-1 border-t border-line py-2.5 first:border-t-0 first:pt-0 last:pb-0"
              >
                <div className="min-w-0">
                  <p className="font-semibold">{title.name}</p>
                  <p className="font-mono text-xs text-mute">{title.proc}</p>
                </div>
                <div className="flex items-center gap-4">
                  {running && (
                    <span className="num text-[13px]">
                      RAM {formatMbToGb(running.memoryMb)}, CPU {running.cpuPercent.toFixed(1)}%
                    </span>
                  )}
                  <Badge tone={running ? 'ok' : 'neutral'}>
                    {running ? 'Đang chạy' : 'Chưa mở'}
                  </Badge>
                </div>
              </li>
            );
          })}
        </ul>
      </Section>

      <Section
        title="App nền ngốn RAM"
        note="App có nhiều tiến trình như Chrome hay Zalo được cộng dồn thành một dòng. Tiến trình Vanguard không bao giờ nằm trong danh sách này."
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
                    <span className="inline-flex gap-2">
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
