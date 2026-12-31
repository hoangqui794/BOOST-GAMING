import { useCallback, useEffect, useState, type ReactNode } from 'react';
import { Badge, Empty, Notice, PageHeader, Section, Table } from '../components/ui';
import { formatDuration, formatMbToGb, formatUnixTime } from '../lib/format';
import { getPerformanceReport, setSessionFps } from '../lib/ipc';
import type { Bottleneck, PerfReport, PerfSession } from '../types';

interface PerformancePageProps {
  /** The "raise TFT's FPS limit" notice, when it applies. */
  fpsCapNotice: ReactNode;
  onError: (message: string) => void;
}

const GAME_NAMES: Record<string, string> = {
  valorant: 'Valorant',
  teamfight_tactics: 'TFT',
  league_of_legends: 'Liên Minh',
};

const VERDICTS: Record<Bottleneck, { short: string; title: string; advice: string }> = {
  ram: {
    short: 'Thiếu RAM',
    title: 'RAM gần cạn',
    advice: 'Đóng bớt Chrome, Zalo hay app nền khác trước khi vào trận.',
  },
  heat: {
    short: 'Quá nóng',
    title: 'GPU phải giảm xung vì nóng',
    advice: 'Kê cao máy, vệ sinh quạt hoặc tăng tốc quạt trong phần mềm của hãng máy.',
  },
  fps_cap: {
    short: 'Giới hạn FPS',
    title: 'Game đang bị giới hạn FPS',
    advice: 'Nâng giới hạn FPS trong cài đặt game cho hợp với màn hình.',
  },
  gpu_power: {
    short: 'GPU thiếu điện',
    title: 'GPU chưa được cấp đủ điện',
    advice: 'Cắm sạc và bật chế độ hiệu năng cao trong phần mềm của hãng máy, ví dụ NitroSense.',
  },
  gpu: {
    short: 'GPU hết sức',
    title: 'GPU đang chạy hết sức',
    advice: 'Hạ mức đồ họa hoặc độ phân giải để tăng FPS.',
  },
  cpu: {
    short: 'CPU hết sức',
    title: 'CPU đang chạy hết sức',
    advice: 'Đóng app nền và bật Power Plan High Performance.',
  },
  none: {
    short: 'Ổn',
    title: 'Chưa thấy phần cứng nào quá tải',
    advice: 'Nếu FPS vẫn thấp, hãy xem giới hạn FPS hoặc V-Sync trong cài đặt game.',
  },
};

function powerReduced(s: PerfSession): boolean {
  return (
    s.gpuPowerLimitW !== null && s.gpuPowerMaxW !== null && s.gpuPowerLimitW < s.gpuPowerMaxW * 0.9
  );
}

/** Saves on Enter or when leaving the field, so typing never fights the 5-second refresh. */
function FpsInput({ session, onSave }: { session: PerfSession; onSave: (fps: number | null) => void }) {
  const saved = session.fpsSeen?.toString() ?? '';
  const [text, setText] = useState(saved);
  useEffect(() => setText(saved), [saved]);

  const commit = () => {
    if (text === saved) return;
    const fps = Number(text);
    if (text === '') onSave(null);
    else if (Number.isInteger(fps) && fps >= 1 && fps <= 1000) onSave(fps);
    else setText(saved);
  };

  return (
    <input
      type="text"
      inputMode="numeric"
      maxLength={4}
      placeholder="Nhập"
      aria-label={`FPS bạn thấy, ${GAME_NAMES[session.game] ?? session.game}, ${formatUnixTime(session.startedAtUnix)}`}
      value={text}
      onChange={(e) => setText(e.target.value.replace(/\D/g, ''))}
      onBlur={commit}
      onKeyDown={(e) => {
        if (e.key === 'Enter') e.currentTarget.blur();
      }}
      className="num h-9 w-20 rounded-md bg-raised px-3 text-[15px] text-ink placeholder:text-mute"
    />
  );
}

export function PerformancePage({ fpsCapNotice, onError }: PerformancePageProps) {
  const [report, setReport] = useState<PerfReport | null>(null);
  const [failed, setFailed] = useState(false);

  const refresh = useCallback(async () => {
    try {
      setReport(await getPerformanceReport());
      setFailed(false);
    } catch {
      setFailed(true);
    }
  }, []);

  useEffect(() => {
    void refresh();
    const timer = window.setInterval(() => {
      if (!document.hidden) void refresh();
    }, 5000);
    return () => window.clearInterval(timer);
  }, [refresh]);

  const saveFps = async (id: number, fps: number | null) => {
    try {
      await setSessionFps(id, fps);
      await refresh();
    } catch {
      onError('Chưa lưu được FPS. Hãy thử lại.');
    }
  };

  const live = report?.live ?? null;
  const gpu = report?.liveGpu ?? null;
  const sessions = report?.sessions ?? [];
  const reducedOn = live ?? sessions[0];

  const readouts = [
    {
      label: 'GPU',
      value: gpu?.usagePercent != null ? `${gpu.usagePercent.toFixed(0)}%` : '—',
      note: live?.gpuAvg != null ? `Trung bình ${live.gpuAvg.toFixed(0)}%` : 'Chỉ đọc được GPU NVIDIA',
    },
    {
      label: 'Nhiệt độ GPU',
      value: gpu?.temperatureC != null ? `${gpu.temperatureC.toFixed(0)}°C` : '—',
      note: live?.gpuTempMax != null ? `Cao nhất ${live.gpuTempMax.toFixed(0)}°C` : '',
    },
    {
      label: 'Điện GPU',
      value: gpu?.powerW != null ? `${gpu.powerW.toFixed(0)} W` : '—',
      note:
        live && live.gpuPowerLimitW !== null && live.gpuPowerMaxW !== null
          ? `Được cấp ${live.gpuPowerLimitW.toFixed(0)}/${live.gpuPowerMaxW.toFixed(0)} W`
          : '',
    },
    {
      label: 'CPU',
      value: report?.liveCpuPercent != null ? `${report.liveCpuPercent.toFixed(0)}%` : '—',
      note: live ? `Trung bình ${live.cpuAvg.toFixed(0)}%` : '',
    },
    {
      label: 'RAM còn trống',
      value: report?.liveRamFreeMb != null ? formatMbToGb(report.liveRamFreeMb) : '—',
      note: live ? `Thấp nhất ${formatMbToGb(live.ramFreeMinMb)}` : '',
    },
  ];

  return (
    <div className="space-y-5">
      <PageHeader
        title="Hiệu năng trong trận"
        note="App tự ghi khi bạn chơi game, để biết cái gì đang giữ FPS lại."
      />

      {fpsCapNotice}

      {failed && <Notice tone="bad">Chưa đọc được số liệu hiệu năng. App sẽ tự thử lại.</Notice>}

      <Section title={live ? `Đang ghi: ${GAME_NAMES[live.game] ?? live.game}` : 'Trận hiện tại'}>
        {live ? (
          <>
            <p className="font-display text-[32px] leading-tight font-semibold">
              {VERDICTS[live.bottleneck].title}
            </p>
            <p className="mt-1 text-mute">
              {VERDICTS[live.bottleneck].advice} Đã ghi {formatDuration(live.durationSecs)}.
            </p>
            <dl className="mt-5 grid grid-cols-3 gap-x-4 gap-y-4 border-t border-line pt-4 min-[1000px]:grid-cols-5">
              {readouts.map((r) => (
                <div key={r.label} className="min-w-0">
                  <dt className="text-[13px] text-mute">{r.label}</dt>
                  <dd className="num text-2xl leading-tight font-semibold">{r.value}</dd>
                  <dd className="text-[13px] text-mute">{r.note}</dd>
                </div>
              ))}
            </dl>
          </>
        ) : (
          <Empty>Chưa mở game. Vào trận rồi quay lại đây, số liệu có sau khoảng 15 giây.</Empty>
        )}
        {reducedOn && powerReduced(reducedOn) && reducedOn.bottleneck !== 'gpu_power' && (
          <div className="mt-4">
            <Notice tone="warn">
              GPU chỉ được cấp {reducedOn.gpuPowerLimitW?.toFixed(0)} W, tối đa là{' '}
              {reducedOn.gpuPowerMaxW?.toFixed(0)} W. Cắm sạc và bật chế độ hiệu năng cao trong phần
              mềm của hãng máy (ví dụ NitroSense) để GPU chạy mạnh hơn.
            </Notice>
          </div>
        )}
      </Section>

      <Section
        title="So sánh các lần chơi"
        note="Nhập FPS bạn thấy trong game để so trước và sau mỗi lần chỉnh. Lần chơi dưới 2 phút không được lưu."
      >
        {sessions.length === 0 ? (
          <Empty>Chưa có lần chơi nào. Giữ app chạy ở khay hệ thống khi bạn chơi.</Empty>
        ) : (
          <Table head={['Lần chơi', 'FPS bạn thấy', 'GPU', 'Nóng nhất', 'CPU', 'RAM trống ít nhất', 'Kết luận']}>
            {sessions.map((s) => (
              <tr key={s.id}>
                <td>
                  <p className="font-semibold">
                    {GAME_NAMES[s.game] ?? s.game}
                    {s.fpsCap !== null && (
                      <span className="font-normal text-mute">
                        {s.fpsCap === 0 ? ', không giới hạn' : `, giới hạn ${s.fpsCap} FPS`}
                      </span>
                    )}
                  </p>
                  <p className="num text-mute">
                    {formatUnixTime(s.startedAtUnix)}, {formatDuration(s.durationSecs)}
                  </p>
                </td>
                <td>
                  <FpsInput session={s} onSave={(fps) => void saveFps(s.id, fps)} />
                </td>
                <td className="num">
                  {s.gpuAvg !== null ? `${s.gpuAvg.toFixed(0)}%` : '—'}
                  {s.gpuPowerLimitW !== null && (
                    <span className="block whitespace-nowrap text-mute">{s.gpuPowerLimitW.toFixed(0)} W</span>
                  )}
                </td>
                <td className="num">{s.gpuTempMax !== null ? `${s.gpuTempMax.toFixed(0)}°C` : '—'}</td>
                <td className="num">{s.cpuAvg.toFixed(0)}%</td>
                <td className="num">{formatMbToGb(s.ramFreeMinMb)}</td>
                <td>
                  <Badge tone={s.bottleneck === 'none' ? 'ok' : 'warn'}>
                    {VERDICTS[s.bottleneck].short}
                  </Badge>
                </td>
              </tr>
            ))}
          </Table>
        )}
      </Section>
    </div>
  );
}
