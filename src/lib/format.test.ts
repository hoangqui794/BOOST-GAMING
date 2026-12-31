import { describe, expect, it } from 'vitest';
import {
  computePingStats,
  formatBytes,
  formatDuration,
  formatMbToGb,
  formatMs,
  formatPowerPlanLabel,
  getPingTier,
  isRefreshRateSuboptimal,
} from './format';

describe('format helpers', () => {
  it('formats MB to GB safely', () => {
    expect(formatMbToGb(16384)).toBe('16.0 GB');
    expect(formatMbToGb(-10)).toBe('0.0 GB');
  });

  it('formats play time', () => {
    expect(formatDuration(45)).toBe('45 giây');
    expect(formatDuration(125)).toBe('2 phút');
    expect(formatDuration(3600)).toBe('1 giờ');
    expect(formatDuration(5400)).toBe('1 giờ 30 phút');
    expect(formatDuration(-1)).toBe('—');
  });

  it('formats raw byte counts across units', () => {
    expect(formatBytes(0)).toBe('0 B');
    expect(formatBytes(-5)).toBe('0 B');
    expect(formatBytes(512)).toBe('512 B');
    expect(formatBytes(2048)).toBe('2.0 KB');
    expect(formatBytes(5 * 1024 * 1024)).toBe('5.0 MB');
    expect(formatBytes(2.5 * 1024 * 1024 * 1024)).toBe('2.50 GB');
  });

  it('classifies ping quality tiers accurately', () => {
    expect(getPingTier(14)).toBe('good');
    expect(getPingTier(48)).toBe('warn');
    expect(getPingTier(95)).toBe('bad');
    expect(getPingTier(null)).toBe('bad');
  });

  it('formats millisecond latency with timeout fallback', () => {
    expect(formatMs(12.34)).toBe('12.3 ms');
    expect(formatMs(null)).toBe('Timeout');
  });

  it('detects suboptimal monitor refresh rate', () => {
    expect(isRefreshRateSuboptimal(60, 144)).toBe(true);
    expect(isRefreshRateSuboptimal(144, 144)).toBe(false);
    expect(isRefreshRateSuboptimal(null, 144)).toBe(false);
  });

  it('maps canonical Windows power plan GUIDs', () => {
    expect(formatPowerPlanLabel('8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c')).toBe('High Performance');
    expect(formatPowerPlanLabel('381b4222-f694-41f0-9685-ff5bb260df2e')).toBe('Balanced');
    expect(formatPowerPlanLabel(null)).toBe('Chưa xác định');
  });

  it('computes live ping stats safely with timeouts', () => {
    const stats = computePingStats([10, 14, null, 12]);
    expect(stats.minMs).toBe(10);
    expect(stats.maxMs).toBe(14);
    expect(stats.avgMs).toBe(12);
    expect(stats.jitterMs).toBe(3);
    expect(stats.lossPercent).toBe(25);
  });

  it('handles empty or all-timeout ping samples', () => {
    expect(computePingStats([]).avgMs).toBeNull();
    expect(computePingStats([null, null]).lossPercent).toBe(100);
    expect(computePingStats([null, null]).avgMs).toBeNull();
  });
});
