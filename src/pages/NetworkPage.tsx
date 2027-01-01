import { useEffect, useState } from 'react';
import { Check, Gauge, LoaderCircle, Pause, Play, RefreshCw } from 'lucide-react';
import {
  Badge,
  Button,
  Code,
  LineChart,
  Notice,
  PageHeader,
  Section,
  SettingRow,
  Switch,
  Table,
} from '../components/ui';
import { computePingStats, formatMs, formatUnixTime, getPingTier } from '../lib/format';
import { probeSinglePing } from '../lib/ipc';
import type {
  AutoDnsStatus,
  DnsPreset,
  NetworkTweaksStatus,
  PingBenchmarkResult,
} from '../types';

interface NetworkPageProps {
  benchmarks: PingBenchmarkResult[];
  benchmarking: boolean;
  isElevated: boolean;
  tweaksStatus: NetworkTweaksStatus | null;
  onRunBenchmark: () => void;
  onFlushDns: () => void;
  /** Resolves to the failure message, or null when the DNS was changed. */
  onSwitchDns: (preset: DnsPreset) => Promise<string | null>;
  autoDns: AutoDnsStatus | null;
  /** Turning it on checks right away. Resolves to the failure message, or null. */
  onAutoDns: (enabled: boolean) => Promise<string | null>;
  /** Both resolve to the failure message, or null when the change was made. */
  onToggleQos: (enabled: boolean) => Promise<string | null>;
  onToggleLowLatency: (enabled: boolean) => Promise<string | null>;
}

const DNS_CHOICES: Array<{ id: DnsPreset; label: string; desc: string }> = [
  { id: 'cloudflare', label: 'Cloudflare', desc: '1.1.1.1 / 1.0.0.1' },
  { id: 'google', label: 'Google DNS', desc: '8.8.8.8 / 8.8.4.4' },
  { id: 'quad9', label: 'Quad9', desc: '9.9.9.9 / 149.112.112.112' },
  { id: 'open_dns', label: 'OpenDNS', desc: '208.67.222.222' },
  { id: 'dhcp', label: 'Mặc định (DHCP)', desc: 'Tự động theo nhà mạng' },
];

const LIVE_TARGETS = DNS_CHOICES.filter((d) => d.id !== 'dhcp');
const LIVE_SLOTS = 30;

const TIER_TEXT = { good: 'text-ok', warn: 'text-warn', bad: 'text-bad' };
const TIER_BAR = { good: 'bg-ok', warn: 'bg-warn', bad: 'bg-bad' };

/** A switch that spells out its state, since these changes need a moment and may be refused. */
function TweakSwitch({
  label,
  checked,
  busy,
  disabled,
  onChange,
}: {
  label: string;
  checked: boolean;
  busy: boolean;
  disabled: boolean;
  onChange: (enabled: boolean) => void;
}) {
  return (
    <div className="flex items-center gap-3" aria-busy={busy}>
      <span
        className={`flex items-center gap-1.5 text-[13px] font-semibold ${
          busy ? 'text-brand-soft' : checked ? 'text-ok' : 'text-mute'
        }`}
      >
        {busy && <LoaderCircle className="h-4 w-4 animate-spin" aria-hidden="true" />}
        {busy ? 'Đang áp dụng' : checked ? 'Đang bật' : 'Đang tắt'}
      </span>
      <Switch label={label} checked={checked} disabled={disabled} onChange={onChange} />
    </div>
  );
}

export function NetworkPage({
  benchmarks,
  benchmarking,
  isElevated,
  tweaksStatus,
  onRunBenchmark,
  onFlushDns,
  onSwitchDns,
  autoDns,
  onAutoDns,
  onToggleQos,
  onToggleLowLatency,
}: NetworkPageProps) {
  const [liveTarget, setLiveTarget] = useState<DnsPreset>('cloudflare');
  const [liveRunning, setLiveRunning] = useState(false);
  const [liveSamples, setLiveSamples] = useState<Array<number | null>>([]);
  const [applyingDns, setApplyingDns] = useState<DnsPreset | null>(null);
  const [dnsFailure, setDnsFailure] = useState<string | null>(null);

  const [applyingTweak, setApplyingTweak] = useState<'qos' | 'tcp' | null>(null);
  const [tweakFailure, setTweakFailure] = useState<string | null>(null);

  const applyTweak = async (tweak: 'qos' | 'tcp', enabled: boolean) => {
    setTweakFailure(null);
    setApplyingTweak(tweak);
    setTweakFailure(await (tweak === 'qos' ? onToggleQos(enabled) : onToggleLowLatency(enabled)));
    setApplyingTweak(null);
  };

  const [togglingAutoDns, setTogglingAutoDns] = useState(false);

  const toggleAutoDns = async (enabled: boolean) => {
    setDnsFailure(null);
    setTogglingAutoDns(true);
    setDnsFailure(await onAutoDns(enabled));
    setTogglingAutoDns(false);
  };

  const applyDns = async (preset: DnsPreset) => {
    setDnsFailure(null);
    setApplyingDns(preset);
    setDnsFailure(await onSwitchDns(preset));
    setApplyingDns(null);
  };

  useEffect(() => {
    if (!liveRunning) return;
    let cancelled = false;

    const sample = () => {
      if (document.hidden) return;
      void probeSinglePing(liveTarget)
        .then((point) => {
          if (cancelled) return;
          setLiveSamples((prev) => [...prev.slice(-(LIVE_SLOTS - 1)), point.rttMs]);
        })
        .catch(() => {});
    };

    sample();
    const timer = window.setInterval(sample, 2000);
    return () => {
      cancelled = true;
      window.clearInterval(timer);
    };
  }, [liveRunning, liveTarget]);

  const stats = computePingStats(liveSamples);
  const hasSamples = liveSamples.length > 0;
  const latest = liveSamples[liveSamples.length - 1] ?? null;
  const chartMax = Math.max(40, Math.ceil((stats.maxMs ?? 0) / 20) * 20);

  const slowest = Math.max(60, ...benchmarks.map((b) => b.latencyMs ?? 0));
  const fastestId = benchmarks.find((b) => b.latencyMs !== null)?.id;
  // The backend returns benchmarks fastest first; unmeasured choices keep their place after them.
  const rank = (id: DnsPreset) => {
    const i = benchmarks.findIndex((b) => b.id === id);
    return i === -1 ? benchmarks.length : i;
  };
  const dnsRows = [...DNS_CHOICES].sort((a, b) => rank(a.id) - rank(b.id));

  // The TCP tweak has two halves; it only counts as on when Windows has both.
  const throttlingDisabled = tweaksStatus?.throttlingDisabled ?? false;
  const tcpAdapterSet = (tweaksStatus?.tcpNodelayInterfaces ?? 0) > 0;
  const tcpPartial = throttlingDisabled !== tcpAdapterSet;
  const qosPartial = tweaksStatus?.qosPartial ?? false;
  const qosNeedsRestart = tweaksStatus?.qosNeedsRestart ?? false;

  const readouts = [
    { label: 'Thấp nhất', value: formatMs(stats.minMs) },
    { label: 'Trung bình', value: formatMs(stats.avgMs) },
    { label: 'Cao nhất', value: formatMs(stats.maxMs) },
    { label: 'Jitter', value: formatMs(stats.jitterMs) },
    { label: 'Mất gói', value: `${stats.lossPercent}%`, bad: stats.lossPercent > 0 },
  ];

  return (
    <div className="space-y-5">
      <PageHeader title="Mạng" note="Theo dõi ping, chọn DNS nhanh nhất và giảm trễ gói tin game.">
        <Button onClick={onFlushDns}>
          <RefreshCw className="h-4 w-4" aria-hidden="true" />
          Xóa cache DNS
        </Button>
      </PageHeader>

      <Section
        title="Ping trực tiếp"
        note={`Đo TCP mỗi 2 giây, giữ ${LIVE_SLOTS} mẫu gần nhất. Vạch đỏ là lần đo bị mất gói.`}
        actions={
          <>
            <select
              aria-label="Chọn máy chủ đo ping trực tiếp"
              value={liveTarget}
              onChange={(e) => {
                setLiveTarget(e.target.value as DnsPreset);
                setLiveSamples([]);
              }}
              className="h-10 rounded-md bg-raised px-3 font-semibold text-ink"
            >
              {LIVE_TARGETS.map((t) => (
                <option key={t.id} value={t.id}>
                  {t.label}
                </option>
              ))}
            </select>
            <Button
              variant={liveRunning ? 'secondary' : 'primary'}
              onClick={() => setLiveRunning((v) => !v)}
            >
              {liveRunning ? (
                <Pause className="h-4 w-4" aria-hidden="true" />
              ) : (
                <Play className="h-4 w-4" aria-hidden="true" />
              )}
              {liveRunning ? 'Dừng' : 'Bắt đầu đo'}
            </Button>
          </>
        }
      >
        <div className="grid items-stretch gap-x-8 gap-y-4 min-[860px]:grid-cols-[180px_minmax(0,1fr)]">
          <div>
            <p
              className={`num text-[64px] leading-none font-bold ${
                hasSamples ? TIER_TEXT[getPingTier(latest)] : 'text-mute'
              }`}
            >
              {latest !== null ? (
                <>
                  {latest.toFixed(0)}
                  <span className="text-2xl"> ms</span>
                </>
              ) : (
                '—'
              )}
            </p>
            <p className="mt-2 text-[13px] text-mute">
              {!hasSamples
                ? 'Chưa đo'
                : latest === null
                  ? 'Lần đo vừa rồi không phản hồi'
                  : 'Lần đo gần nhất'}
            </p>
          </div>
          <div className="flex h-36 gap-3 py-2">
            <LineChart
              className="h-full min-w-0 flex-1"
              label="Biểu đồ độ trễ ping trực tiếp"
              max={chartMax}
              slots={Math.min(LIVE_SLOTS, Math.max(10, liveSamples.length))}
              series={[{ values: liveSamples, color: 'var(--color-brand-hover)', fill: true }]}
            />
            <div
              className="num -my-2 flex flex-col justify-between text-right text-xs text-mute"
              aria-hidden="true"
            >
              <span>{chartMax} ms</span>
              <span>{chartMax / 2} ms</span>
              <span>0 ms</span>
            </div>
          </div>
        </div>
        <dl className="mt-4 grid grid-cols-3 gap-x-4 gap-y-3 border-t border-line pt-4 min-[860px]:grid-cols-5">
          {readouts.map((r) => (
            <div key={r.label}>
              <dt className="text-[13px] text-mute">{r.label}</dt>
              <dd className={`num text-lg font-semibold ${hasSamples && r.bad ? 'text-bad' : ''}`}>
                {hasSamples ? r.value : '—'}
              </dd>
            </div>
          ))}
        </dl>
      </Section>

      <Section
        title="Máy chủ DNS"
        note={
          isElevated
            ? 'Độ trễ là thời gian máy chủ trả lời một lần hỏi tên miền.'
            : 'Khi bấm Áp dụng, Windows sẽ hỏi quyền Admin. Chọn Yes, app mở lại và đổi DNS giúp bạn.'
        }
        actions={
          <>
            <Button variant="primary" onClick={onRunBenchmark} disabled={benchmarking}>
              <Gauge className={`h-4 w-4 ${benchmarking ? 'animate-pulse' : ''}`} aria-hidden="true" />
              {benchmarking ? 'Đang đo...' : benchmarks.length ? 'Đo lại' : 'Đo tốc độ DNS'}
            </Button>
          </>
        }
      >
        {dnsFailure && (
          <div className="mb-3">
            <Notice tone="bad">Chưa đổi được DNS. {dnsFailure}</Notice>
          </div>
        )}
        <div className="mb-4 border-b border-line pb-4">
          <SettingRow
            title="Tự chọn DNS nhanh nhất"
            note={
              <>
                Tự kiểm tra mỗi phút, kể cả khi đang chơi. Chỉ đổi khi có máy chủ nhanh hơn rõ rệt,
                không làm ngắt trận và không đụng tới DNS bạn tự đặt.
                {autoDns?.enabled && autoDns.message && (
                  <span className="mt-1 block text-ink">
                    {autoDns.message}
                    {autoDns.lastCheckedUnix !== null && (
                      <span className="text-mute"> ({formatUnixTime(autoDns.lastCheckedUnix)})</span>
                    )}
                  </span>
                )}
              </>
            }
          >
            <TweakSwitch
              label="Tự chọn DNS nhanh nhất"
              checked={autoDns?.enabled ?? false}
              busy={togglingAutoDns}
              disabled={togglingAutoDns || applyingDns !== null}
              onChange={(enabled) => void toggleAutoDns(enabled)}
            />
          </SettingRow>
        </div>
        {tweaksStatus?.vpnInUse && (
          <p className="mb-3">
            Đang bật VPN, nên máy có thể đang dùng DNS của VPN. DNS chọn ở đây chỉ áp cho card mạng
            của máy, còn VPN được giữ nguyên.
          </p>
        )}
        {tweaksStatus?.customDns && (
          <p className="mb-3">
            Đang dùng DNS bạn tự đặt: <span className="num">{tweaksStatus.customDns}</span>
          </p>
        )}
        <Table head={['Máy chủ', 'Độ trễ', 'Jitter', 'Mất gói', '']}>
          {dnsRows.map((dns) => {
            const result = benchmarks.find((b) => b.id === dns.id);
            const tier = getPingTier(result?.latencyMs ?? null);
            const busy = applyingDns === dns.id;
            const active = !busy && tweaksStatus?.activeDns === dns.id;
            return (
              <tr key={dns.id}>
                <td>
                  <div className="flex flex-wrap items-center gap-2">
                    <span className="font-semibold">{dns.label}</span>
                    {dns.id === fastestId && <Badge tone="ok">Nhanh nhất</Badge>}
                  </div>
                  <span className="num text-mute">{dns.desc}</span>
                </td>
                <td className="w-[34%]">
                  {result ? (
                    <div className="flex items-center gap-3">
                      <span className={`num w-16 shrink-0 ${TIER_TEXT[tier]}`}>
                        {formatMs(result.latencyMs)}
                      </span>
                      <span className="h-2 min-w-12 flex-1" aria-hidden="true">
                        <span
                          className={`block h-full rounded-full ${TIER_BAR[tier]}`}
                          style={{ width: `${((result.latencyMs ?? slowest) / slowest) * 100}%` }}
                        />
                      </span>
                    </div>
                  ) : (
                    <span className="text-mute">{benchmarks.length > 0 ? 'Không đo được' : 'Chưa đo'}</span>
                  )}
                </td>
                <td className="num whitespace-nowrap">
                  {result && result.jitterMs !== null ? `${result.jitterMs.toFixed(1)} ms` : '—'}
                </td>
                <td className={`num ${result && result.packetLossPercent > 0 ? 'text-bad' : ''}`}>
                  {result ? `${result.packetLossPercent.toFixed(0)}%` : '—'}
                </td>
                <td className="text-right">
                  <Button
                    size="sm"
                    variant={active ? 'primary' : 'secondary'}
                    className="min-w-[128px]"
                    aria-pressed={active}
                    aria-busy={busy}
                    disabled={applyingDns !== null || togglingAutoDns}
                    onClick={() => void applyDns(dns.id)}
                    aria-label={`${busy ? 'Đang áp dụng' : active ? 'Đang dùng' : 'Áp dụng'} DNS ${dns.label}`}
                  >
                    {busy && <LoaderCircle className="h-4 w-4 animate-spin" aria-hidden="true" />}
                    {active && <Check className="h-4 w-4" aria-hidden="true" />}
                    {busy ? 'Đang áp dụng' : active ? 'Đang dùng' : 'Áp dụng'}
                  </Button>
                </td>
              </tr>
            );
          })}
        </Table>
      </Section>

      <Section
        title="Giảm trễ gói tin"
        note={
          isElevated
            ? undefined
            : 'Khi gạt công tắc, Windows sẽ hỏi quyền Admin. Chọn Yes, app mở lại và làm tiếp giúp bạn.'
        }
      >
        {tweakFailure && (
          <div className="mb-4">
            <Notice tone="bad">Chưa thay đổi được. {tweakFailure}</Notice>
          </div>
        )}
        <SettingRow
          title="Ưu tiên gói tin game (QoS DSCP 46)"
          badge={
            <>
              {!isElevated && <Badge tone="warn">Cần Admin</Badge>}
              {qosPartial && <Badge tone="warn">Mới bật một phần</Badge>}
              {qosNeedsRestart && <Badge tone="warn">Chờ khởi động lại</Badge>}
            </>
          }
          note={
            <>
              Xếp <Code>VALORANT-Win64-Shipping.exe</Code>,{' '}
              <Code>TFTClient-Win64-Shipping.exe</Code> và <Code>League of Legends.exe</Code> lên
              đầu hàng đợi mạng của Windows.
              {qosPartial && (
                <span className="mt-1 block text-warn">
                  Windows đang chỉ áp dụng cho mạng công ty. Gạt công tắc để bật cho mạng ở nhà.
                </span>
              )}
              {qosNeedsRestart && (
                <span className="mt-1 block text-warn">
                  Windows đọc thiết lập này lúc khởi động. Khởi động lại máy để có hiệu lực.
                </span>
              )}
            </>
          }
        >
          <TweakSwitch
            label="Ưu tiên gói tin game"
            checked={tweaksStatus?.qosEnabled ?? false}
            busy={applyingTweak === 'qos'}
            disabled={applyingTweak !== null}
            onChange={(enabled) => void applyTweak('qos', enabled)}
          />
        </SettingRow>
        <SettingRow
          title="TCP độ trễ thấp"
          badge={
            <>
              {!isElevated && <Badge tone="warn">Cần Admin</Badge>}
              {tcpPartial && <Badge tone="warn">Mới bật một phần</Badge>}
            </>
          }
          note={
            <>
              Tắt giới hạn băng thông đa phương tiện (<Code>NetworkThrottlingIndex</Code>) và bật{' '}
              <Code>TCPNoDelay</Code>, <Code>TcpAckFrequency</Code> trên card mạng đang dùng.
              {tcpPartial && (
                <span className="mt-1 block text-warn">
                  {throttlingDisabled
                    ? 'Đã tắt giới hạn băng thông, nhưng card mạng chưa được đặt. Gạt công tắc để bật nốt.'
                    : 'Card mạng đã được đặt, nhưng giới hạn băng thông vẫn còn. Gạt công tắc để bật nốt.'}
                </span>
              )}
            </>
          }
        >
          <TweakSwitch
            label="TCP độ trễ thấp"
            checked={throttlingDisabled && tcpAdapterSet}
            busy={applyingTweak === 'tcp'}
            disabled={applyingTweak !== null}
            onChange={(enabled) => void applyTweak('tcp', enabled)}
          />
        </SettingRow>
      </Section>
    </div>
  );
}
