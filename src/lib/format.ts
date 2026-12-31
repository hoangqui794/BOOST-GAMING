export function formatMbToGb(mb: number): string {
  if (!Number.isFinite(mb) || mb < 0) return '0.0 GB';
  return `${(mb / 1024).toFixed(1)} GB`;
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return '0 B';
  if (bytes < 1024) return `${Math.round(bytes)} B`;
  const kb = bytes / 1024;
  if (kb < 1024) return `${kb.toFixed(1)} KB`;
  const mb = kb / 1024;
  if (mb < 1024) return `${mb.toFixed(1)} MB`;
  return `${(mb / 1024).toFixed(2)} GB`;
}

export function formatMs(ms: number | null): string {
  if (ms === null || !Number.isFinite(ms)) return 'Timeout';
  return `${ms.toFixed(1)} ms`;
}

export function getPingTier(avgMs: number | null): 'good' | 'warn' | 'bad' {
  if (avgMs === null || !Number.isFinite(avgMs)) return 'bad';
  if (avgMs <= 30) return 'good';
  if (avgMs <= 65) return 'warn';
  return 'bad';
}

export function isRefreshRateSuboptimal(
  currentHz: number | null,
  maxHz: number | null,
): boolean {
  if (currentHz === null || maxHz === null) return false;
  return maxHz > currentHz + 5;
}

export function formatUnixTime(unixSeconds: number): string {
  if (!Number.isFinite(unixSeconds) || unixSeconds <= 0) return '—';
  return new Date(unixSeconds * 1000).toLocaleString('vi-VN');
}

export function formatDuration(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) return '—';
  if (seconds < 60) return `${Math.round(seconds)} giây`;
  const minutes = Math.floor(seconds / 60);
  if (minutes < 60) return `${minutes} phút`;
  const rest = minutes % 60;
  return rest === 0 ? `${minutes / 60} giờ` : `${Math.floor(minutes / 60)} giờ ${rest} phút`;
}

export function formatPowerPlanLabel(guid: string | null): string {
  if (!guid) return 'Chưa xác định';
  const normalized = guid.toLowerCase();
  if (normalized === '8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c') return 'High Performance';
  if (normalized === '381b4222-f694-41f0-9685-ff5bb260df2e') return 'Balanced';
  if (normalized === 'a1841308-3541-4fab-bc81-f71556f20b4a') return 'Power Saver';
  return 'Custom Scheme';
}

export interface PingStats {
  minMs: number | null;
  avgMs: number | null;
  maxMs: number | null;
  jitterMs: number | null;
  lossPercent: number;
}

export function computePingStats(samples: Array<number | null>): PingStats {
  if (samples.length === 0) {
    return { minMs: null, avgMs: null, maxMs: null, jitterMs: null, lossPercent: 0 };
  }
  const ok = samples.filter((v): v is number => v !== null && Number.isFinite(v));
  const lossPercent = Math.round(((samples.length - ok.length) / samples.length) * 100);
  if (ok.length === 0) {
    return { minMs: null, avgMs: null, maxMs: null, jitterMs: null, lossPercent };
  }
  const minMs = Math.min(...ok);
  const maxMs = Math.max(...ok);
  const avgMs = ok.reduce((sum, v) => sum + v, 0) / ok.length;
  let jitterMs = 0;
  if (ok.length >= 2) {
    let diffSum = 0;
    for (let i = 1; i < ok.length; i++) {
      const curr = ok[i];
      const prev = ok[i - 1];
      if (curr !== undefined && prev !== undefined) {
        diffSum += Math.abs(curr - prev);
      }
    }
    jitterMs = diffSum / (ok.length - 1);
  }
  return {
    minMs: Math.round(minMs * 10) / 10,
    avgMs: Math.round(avgMs * 10) / 10,
    maxMs: Math.round(maxMs * 10) / 10,
    jitterMs: Math.round(jitterMs * 10) / 10,
    lossPercent,
  };
}
