import { useEffect, useState } from 'react';
import { Activity, Pause, Play, RefreshCw, Shield, Trash2, Wifi, Zap } from 'lucide-react';
import { computePingStats, formatMs, getPingTier } from '../lib/format';
import { probeSinglePing } from '../lib/ipc';
import type { DnsPreset, NetworkTweaksStatus, PingBenchmarkResult } from '../types';

interface NetworkPageProps {
  benchmarks: PingBenchmarkResult[];
  benchmarking: boolean;
  isElevated: boolean;
  tweaksStatus: NetworkTweaksStatus | null;
  onRunBenchmark: () => void;
  onFlushDns: () => void;
  onSwitchDns: (preset: DnsPreset) => void;
  onToggleQos: (enabled: boolean) => void;
  onToggleLowLatency: (enabled: boolean) => void;
}

const DNS_CHOICES: Array<{ id: DnsPreset; label: string; desc: string }> = [
  { id: 'cloudflare', label: 'Cloudflare', desc: '1.1.1.1 / 1.0.0.1' },
  { id: 'google', label: 'Google DNS', desc: '8.8.8.8 / 8.8.4.4' },
  { id: 'quad9', label: 'Quad9', desc: '9.9.9.9 / 149.112.112.112' },
  { id: 'open_dns', label: 'OpenDNS', desc: '208.67.222.222' },
  { id: 'dhcp', label: 'Mặc định (DHCP)', desc: 'Tự động theo nhà mạng' },
];

const LIVE_TARGETS: Array<{ id: DnsPreset; label: string }> = [
  { id: 'cloudflare', label: 'Cloudflare' },
  { id: 'google', label: 'Google DNS' },
  { id: 'quad9', label: 'Quad9' },
  { id: 'open_dns', label: 'OpenDNS' },
];

export function NetworkPage({
  benchmarks,
  benchmarking,
  isElevated,
  tweaksStatus,
  onRunBenchmark,
  onFlushDns,
  onSwitchDns,
  onToggleQos,
  onToggleLowLatency,
}: NetworkPageProps) {
  const [liveTarget, setLiveTarget] = useState<DnsPreset>('cloudflare');
  const [liveRunning, setLiveRunning] = useState(false);
  const [liveSamples, setLiveSamples] = useState<Array<number | null>>([]);

  useEffect(() => {
    if (!liveRunning) return;
    let cancelled = false;

    const sample = () => {
      if (document.hidden) return;
      void probeSinglePing(liveTarget)
        .then((point) => {
          if (cancelled) return;
          setLiveSamples((prev) => [...prev.slice(-29), point.rttMs]);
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

  const maxMs = Math.max(60, ...benchmarks.map((b) => (b.avgMs !== null ? b.avgMs : 0)));
  const stats = computePingStats(liveSamples);

  const chartMax = Math.max(
    40,
    ...liveSamples.filter((v): v is number => v !== null),
  );
  const validPoints = liveSamples
    .map((v, idx) => {
      if (v === null) return null;
      const x = liveSamples.length > 1 ? (idx / (liveSamples.length - 1)) * 560 : 280;
      const y = 96 - Math.min(90, (v / chartMax) * 86);
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .filter((p): p is string => p !== null)
    .join(' ');

  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-bold tracking-tight text-white">Boost Mạng nội bộ</h1>
          <p className="mt-1 text-sm text-slate-400">
            Theo dõi Ping/Jitter trực tiếp, tối ưu QoS DSCP 46, TCP Low-Latency và đổi DNS an toàn.
          </p>
        </div>
        <div className="flex flex-wrap gap-2">
          <button
            type="button"
            onClick={onFlushDns}
            className="inline-flex min-h-[44px] items-center gap-2 rounded-lg border border-slate-700 bg-transparent px-4 py-2 text-sm font-medium text-slate-200 transition-all duration-200 hover:bg-slate-800/60"
          >
            <Trash2 className="h-4 w-4" aria-hidden="true" />
            Flush DNS
          </button>
          <button
            type="button"
            onClick={onRunBenchmark}
            disabled={benchmarking}
            className="inline-flex min-h-[44px] items-center gap-2 rounded-lg bg-blue-600 px-4 py-2 text-sm font-medium text-white shadow-sm transition-all duration-200 hover:bg-blue-500 active:scale-[0.98] disabled:opacity-60"
          >
            <RefreshCw className={`h-4 w-4 ${benchmarking ? 'animate-spin' : ''}`} aria-hidden="true" />
            {benchmarking ? 'Đang đo...' : 'Đo DNS Benchmark'}
          </button>
        </div>
      </div>

      <section className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md">
        <div className="flex flex-wrap items-center justify-between gap-3">
          <div className="flex items-center gap-2">
            <Activity className="h-5 w-5 text-emerald-400" aria-hidden="true" />
            <h2 className="text-lg font-semibold tracking-tight text-slate-100">
              Biểu đồ Ping / Jitter Live (TCP 2s/lần)
            </h2>
          </div>
          <div className="flex flex-wrap items-center gap-2">
            <select
              aria-label="Chọn máy chủ đo Ping trực tiếp"
              value={liveTarget}
              onChange={(e) => {
                setLiveTarget(e.target.value as DnsPreset);
                setLiveSamples([]);
              }}
              className="min-h-[44px] rounded-xl border border-slate-700 bg-slate-950/70 px-3 text-xs font-medium text-slate-100 outline-none focus:border-blue-500"
            >
              {LIVE_TARGETS.map((t) => (
                <option key={t.id} value={t.id}>
                  {t.label}
                </option>
              ))}
            </select>
            <button
              type="button"
              onClick={() => setLiveRunning((v) => !v)}
              className={`inline-flex min-h-[44px] items-center gap-2 rounded-lg px-4 py-2 text-sm font-medium transition-all ${
                liveRunning
                  ? 'border border-amber-500/30 bg-amber-500/15 text-amber-300 hover:bg-amber-500/25'
                  : 'bg-emerald-600 text-white hover:bg-emerald-500'
              }`}
            >
              {liveRunning ? (
                <>
                  <Pause className="h-4 w-4" aria-hidden="true" />
                  Dừng
                </>
              ) : (
                <>
                  <Play className="h-4 w-4" aria-hidden="true" />
                  Bắt đầu theo dõi
                </>
              )}
            </button>
          </div>
        </div>

        <div className="mt-4 flex flex-wrap gap-2 text-xs">
          <span className="rounded-full border border-slate-700 bg-slate-950/70 px-2.5 py-1 text-slate-300">
            Min: <strong className="text-emerald-400">{formatMs(stats.minMs)}</strong>
          </span>
          <span className="rounded-full border border-slate-700 bg-slate-950/70 px-2.5 py-1 text-slate-300">
            Avg: <strong className="text-white">{formatMs(stats.avgMs)}</strong>
          </span>
          <span className="rounded-full border border-slate-700 bg-slate-950/70 px-2.5 py-1 text-slate-300">
            Max: <strong className="text-amber-300">{formatMs(stats.maxMs)}</strong>
          </span>
          <span className="rounded-full border border-slate-700 bg-slate-950/70 px-2.5 py-1 text-slate-300">
            Jitter: <strong className="text-blue-300">{formatMs(stats.jitterMs)}</strong>
          </span>
          <span className="rounded-full border border-slate-700 bg-slate-950/70 px-2.5 py-1 text-slate-300">
            Loss:{' '}
            <strong className={stats.lossPercent > 0 ? 'text-rose-400' : 'text-emerald-400'}>
              {stats.lossPercent}%
            </strong>
          </span>
        </div>

        <div className="mt-4 rounded-xl border border-slate-800/80 bg-slate-950/70 p-4">
          {liveSamples.length === 0 ? (
            <p className="py-8 text-center text-xs text-slate-400">
              Bấm <strong className="text-slate-200">Bắt đầu theo dõi</strong> để ghi lại 30 mẫu độ trễ gần nhất.
            </p>
          ) : (
            <svg
              viewBox="0 0 560 104"
              className="h-28 w-full overflow-visible"
              role="img"
              aria-label="Biểu đồ đường độ trễ Ping trực tiếp"
            >
              <line x1="0" y1="24" x2="560" y2="24" stroke="#1e293b" strokeDasharray="4 4" />
              <line x1="0" y1="60" x2="560" y2="60" stroke="#1e293b" strokeDasharray="4 4" />
              <line x1="0" y1="96" x2="560" y2="96" stroke="#334155" />
              {validPoints && (
                <polyline
                  fill="none"
                  stroke="#34d399"
                  strokeWidth="2.5"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                  points={validPoints}
                />
              )}
            </svg>
          )}
        </div>
      </section>

      <section className="grid grid-cols-1 gap-4 md:grid-cols-2">
        <div className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md">
          <div className="flex items-start justify-between gap-2">
            <div className="flex items-center gap-2">
              <Shield className="h-5 w-5 text-blue-400" aria-hidden="true" />
              <h2 className="text-base font-semibold text-white">Policy-based QoS (DSCP 46)</h2>
            </div>
            <span
              className={`rounded-full border px-2.5 py-0.5 text-xs font-semibold ${
                tweaksStatus?.qosEnabled
                  ? 'border-emerald-500/20 bg-emerald-500/10 text-emerald-400'
                  : 'border-amber-500/20 bg-amber-500/10 text-amber-400'
              }`}
            >
              {tweaksStatus?.qosEnabled ? 'Đang BẬT' : 'Chưa bật · Admin'}
            </span>
          </div>
          <p className="mt-2 text-xs leading-relaxed text-slate-400">
            Ưu tiên gói tin cho <code className="text-slate-200">VALORANT-Win64-Shipping.exe</code> và{' '}
            <code className="text-slate-200">League of Legends.exe</code> trong hàng đợi Windows.
          </p>
          <button
            type="button"
            onClick={() => onToggleQos(!(tweaksStatus?.qosEnabled ?? false))}
            className="mt-4 inline-flex min-h-[44px] w-full items-center justify-center rounded-lg bg-blue-600 px-4 py-2 text-sm font-medium text-white transition-all hover:bg-blue-500"
          >
            {tweaksStatus?.qosEnabled ? 'Gỡ chính sách QoS' : 'Bật QoS DSCP 46'}
          </button>
        </div>

        <div className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md">
          <div className="flex items-start justify-between gap-2">
            <div className="flex items-center gap-2">
              <Zap className="h-5 w-5 text-amber-400" aria-hidden="true" />
              <h2 className="text-base font-semibold text-white">TCP Low-Latency & Throttling</h2>
            </div>
            <span
              className={`rounded-full border px-2.5 py-0.5 text-xs font-semibold ${
                tweaksStatus?.throttlingDisabled
                  ? 'border-emerald-500/20 bg-emerald-500/10 text-emerald-400'
                  : 'border-amber-500/20 bg-amber-500/10 text-amber-400'
              }`}
            >
              {tweaksStatus?.throttlingDisabled
                ? `Đã bật (${tweaksStatus.tcpNodelayInterfaces} card)`
                : 'Chưa bật · Admin'}
            </span>
          </div>
          <p className="mt-2 text-xs leading-relaxed text-slate-400">
            Tắt giới hạn băng thông đa phương tiện Windows (<code className="text-slate-200">NetworkThrottlingIndex</code>) và bật{' '}
            <code className="text-slate-200">TCPNoDelay / TcpAckFrequency</code> trên card mạng đang dùng.
          </p>
          <button
            type="button"
            onClick={() => onToggleLowLatency(!(tweaksStatus?.throttlingDisabled ?? false))}
            className="mt-4 inline-flex min-h-[44px] w-full items-center justify-center rounded-lg border border-slate-700 bg-transparent px-4 py-2 text-sm font-medium text-slate-100 transition-all hover:bg-slate-800/60"
          >
            {tweaksStatus?.throttlingDisabled ? 'Khôi phục TCP mặc định' : 'Bật TCP Low-Latency'}
          </button>
        </div>
      </section>

      <section className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md">
        <div className="flex items-center justify-between gap-2">
          <h2 className="text-lg font-semibold tracking-tight text-slate-100">
            Kết quả DNS Benchmark
          </h2>
          <span className="rounded-full border border-emerald-500/20 bg-emerald-500/10 px-2.5 py-0.5 text-xs font-semibold text-emerald-400">
            Không cần Admin
          </span>
        </div>

        {benchmarks.length === 0 ? (
          <div className="mt-4 rounded-xl border border-dashed border-slate-700/80 p-8 text-center">
            <Wifi className="mx-auto h-6 w-6 text-slate-500" aria-hidden="true" />
            <p className="mt-2 text-sm text-slate-400">
              Bấm <span className="font-medium text-slate-200">Đo DNS Benchmark</span> để so sánh 4 máy chủ DNS phổ biến.
            </p>
          </div>
        ) : (
          <div className="mt-4 space-y-3">
            {benchmarks.map((item, idx) => {
              const tier = getPingTier(item.avgMs);
              const pct = item.avgMs !== null ? Math.min(100, (item.avgMs / maxMs) * 100) : 100;
              const barColor =
                tier === 'good'
                  ? 'bg-emerald-500'
                  : tier === 'warn'
                    ? 'bg-amber-500'
                    : 'bg-rose-500';
              const badgeStyle =
                tier === 'good'
                  ? 'border-emerald-500/20 bg-emerald-500/10 text-emerald-400'
                  : tier === 'warn'
                    ? 'border-amber-500/20 bg-amber-500/10 text-amber-400'
                    : 'border-rose-500/20 bg-rose-500/10 text-rose-400';

              return (
                <div
                  key={item.id}
                  className="rounded-xl border border-slate-800/80 bg-slate-950/60 p-4"
                >
                  <div className="flex flex-wrap items-center justify-between gap-2">
                    <div className="flex items-center gap-2">
                      <span className="text-sm font-semibold text-white">{item.label}</span>
                      {idx === 0 && item.avgMs !== null && (
                        <span className="rounded-full border border-emerald-500/20 bg-emerald-500/10 px-2.5 py-0.5 text-xs font-semibold text-emerald-400">
                          Nhanh nhất
                        </span>
                      )}
                    </div>
                    <div className="flex items-center gap-3 text-xs text-slate-300">
                      <span>
                        Jitter:{' '}
                        <strong className="text-white">
                          {item.jitterMs !== null ? `${item.jitterMs.toFixed(1)} ms` : '—'}
                        </strong>
                      </span>
                      <span>
                        Loss:{' '}
                        <strong className={item.packetLossPercent > 0 ? 'text-rose-400' : 'text-emerald-400'}>
                          {item.packetLossPercent.toFixed(0)}%
                        </strong>
                      </span>
                      <span className={`rounded-full border px-2.5 py-0.5 font-semibold ${badgeStyle}`}>
                        {formatMs(item.avgMs)}
                      </span>
                    </div>
                  </div>
                  <div className="mt-3 h-2 w-full overflow-hidden rounded-full bg-slate-800">
                    <div
                      className={`h-full rounded-full transition-all duration-300 ${barColor}`}
                      style={{ width: `${pct}%` }}
                    />
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </section>

      <section className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md">
        <div className="flex flex-wrap items-center justify-between gap-2">
          <div>
            <h2 className="text-lg font-semibold tracking-tight text-slate-100">Đổi DNS nhanh</h2>
            <p className="mt-1 text-xs text-slate-400">
              Chỉ chấp nhận enum DNS cố định ở backend Rust — không thể chèn lệnh shell.
            </p>
          </div>
          {!isElevated && (
            <span className="rounded-full border border-amber-500/20 bg-amber-500/10 px-2.5 py-0.5 text-xs font-semibold text-amber-400">
              Cần chạy quyền Admin để áp dụng
            </span>
          )}
        </div>

        <div className="mt-4 grid grid-cols-1 gap-3 sm:grid-cols-2 xl:grid-cols-3">
          {DNS_CHOICES.map((dns) => (
            <button
              key={dns.id}
              type="button"
              onClick={() => onSwitchDns(dns.id)}
              className="flex min-h-[44px] flex-col items-start rounded-xl border border-slate-700/80 bg-slate-950/60 p-4 text-left transition-all duration-200 hover:border-blue-500/60 hover:bg-slate-800/50 active:scale-[0.98]"
            >
              <span className="text-sm font-semibold text-white">{dns.label}</span>
              <span className="mt-1 font-mono text-xs text-slate-400">{dns.desc}</span>
            </button>
          ))}
        </div>
      </section>
    </div>
  );
}
