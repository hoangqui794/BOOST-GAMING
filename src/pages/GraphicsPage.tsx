import { useState, type ReactNode } from 'react';
import { Check, LoaderCircle } from 'lucide-react';
import {
  Badge,
  Button,
  Empty,
  Notice,
  PageHeader,
  Section,
  SettingRow,
  Switch,
} from '../components/ui';
import { isRefreshRateSuboptimal } from '../lib/format';
import type { GameId, GraphicsOverview, GraphicsPreset } from '../types';

interface GraphicsPageProps {
  overview: GraphicsOverview | null;
  /** The "raise TFT's FPS limit" notice, when it applies. */
  fpsCapNotice: ReactNode;
  loading: boolean;
  onToggleGameMode: (enabled: boolean) => void;
  onToggleTransparency: (enabled: boolean) => void;
  /** Resolves to the failure message, or null when the preset was written. */
  onApplyPreset: (game: GameId, preset: GraphicsPreset) => Promise<string | null>;
  onApplyHighPerfGpu: (game: GameId) => void;
}

const PRESET_LABELS: Array<{ id: GraphicsPreset; label: string; desc: string }> = [
  {
    id: 'ultra_low',
    label: 'Siêu nhẹ (Máy yếu)',
    desc: 'Hạ toàn bộ đồ họa về mức thấp nhất cho máy yếu',
  },
  {
    id: 'competitive_fps',
    label: 'FPS cao nhất',
    desc: 'Tắt bóng & hiệu ứng thừa, tối đa FPS ổn định',
  },
  { id: 'balanced', label: 'Cân bằng', desc: 'Cân bằng độ nét nhân vật và FPS mượt' },
  { id: 'quality', label: 'Hình đẹp', desc: 'Ưu tiên hình ảnh đẹp, vẫn tắt V-Sync' },
];

export function GraphicsPage({
  overview,
  fpsCapNotice,
  loading,
  onToggleGameMode,
  onToggleTransparency,
  onApplyPreset,
  onApplyHighPerfGpu,
}: GraphicsPageProps) {
  const [applying, setApplying] = useState<{ game: GameId; preset: GraphicsPreset } | null>(null);
  const [failure, setFailure] = useState<{ game: GameId; message: string } | null>(null);

  const applyPreset = async (game: GameId, preset: GraphicsPreset) => {
    setFailure(null);
    setApplying({ game, preset });
    const message = await onApplyPreset(game, preset);
    setApplying(null);
    if (message) setFailure({ game, message });
  };

  const allGames: Array<{
    id: GameId;
    title: string;
    file: string;
    configFound: boolean;
    exeFound: boolean;
    highPerf: boolean;
    activePreset: GraphicsPreset | null;
  }> = [
    {
      id: 'valorant',
      title: 'Valorant',
      file: 'GameUserSettings.ini',
      configFound: overview?.valorantConfigFound ?? false,
      exeFound: overview?.valorantExeFound ?? false,
      highPerf: overview?.valorantGpuHighPerf ?? false,
      activePreset: overview?.valorantPreset ?? null,
    },
    {
      id: 'teamfight_tactics',
      title: 'Đấu Trường Chân Lý (TFT)',
      file: 'GameUserSettings.ini',
      configFound: overview?.tftConfigFound ?? false,
      exeFound: overview?.tftExeFound ?? false,
      highPerf: overview?.tftGpuHighPerf ?? false,
      activePreset: overview?.tftPreset ?? null,
    },
    {
      id: 'league_of_legends',
      title: 'Liên Minh Huyền Thoại',
      file: 'game.cfg',
      configFound: overview?.leagueConfigFound ?? false,
      exeFound: overview?.leagueExeFound ?? false,
      highPerf: overview?.leagueGpuHighPerf ?? false,
      activePreset: overview?.leaguePreset ?? null,
    },
  ];

  // Hide games that are not on this PC, unless that would leave nothing to show.
  const installed = allGames.filter((g) => g.exeFound || g.configFound);
  const games = installed.length > 0 ? installed : allGames;

  return (
    <div className="space-y-5">
      <PageHeader
        title="Đồ họa game"
        note="Card đồ họa, tần số quét và mức đồ họa cho từng game."
      />

      {fpsCapNotice}

      <Section title="Card đồ họa và màn hình">
        {loading && !overview ? (
          <div className="h-24 animate-pulse rounded-md bg-raised" />
        ) : !overview || overview.gpus.length === 0 ? (
          <Empty>Chưa đọc được thông tin GPU từ Windows.</Empty>
        ) : (
          <div className="space-y-4">
            {overview.gpus.map((gpu, idx) => (
              <div
                key={`${gpu.name}-${gpu.driverVersion}-${idx}`}
                className="border-t border-line pt-4 first:border-t-0 first:pt-0"
              >
                <div className="flex flex-wrap items-end justify-between gap-x-8 gap-y-3">
                  <div className="min-w-0">
                    <p className="font-display text-2xl leading-tight font-semibold">{gpu.name}</p>
                    <p className="mt-1 text-mute">
                      {gpu.vendor}, driver {gpu.driverVersion}
                      {gpu.resolution ? `, ${gpu.resolution}` : ''}
                    </p>
                  </div>
                  <p className="num text-4xl leading-none font-bold">
                    {gpu.refreshRateHz !== null ? `${gpu.refreshRateHz} Hz` : '—'}
                    {gpu.maxRefreshRateHz && (
                      <span className="text-lg font-normal text-mute">
                        {' '}
                        / tối đa {gpu.maxRefreshRateHz} Hz
                      </span>
                    )}
                  </p>
                </div>
                {isRefreshRateSuboptimal(gpu.refreshRateHz, gpu.maxRefreshRateHz) && (
                  <div className="mt-3">
                    <Notice tone="warn">
                      Màn hình đang chạy {gpu.refreshRateHz} Hz nhưng hỗ trợ tới{' '}
                      {gpu.maxRefreshRateHz} Hz. Mở Windows Display Settings → Advanced Display để
                      tăng tần số quét.
                    </Notice>
                  </div>
                )}
              </div>
            ))}
          </div>
        )}
      </Section>

      <Section
        title="Thiết lập theo game"
        note="Chỉ chỉnh các mục có sẵn trong menu game, không ReShade, không hook. File gốc được sao lưu tự động; đang mở game thì app sẽ từ chối sửa."
      >
        <div
          className={`grid gap-x-5 gap-y-6 min-[860px]:grid-cols-2 ${
            games.length > 2 ? 'min-[1100px]:grid-cols-3' : ''
          }`}
        >
          {games.map((game) => (
            <div key={game.id} className="flex flex-col">
              <div className="flex flex-col items-start gap-1.5">
                <h3 className="text-lg leading-tight font-semibold">{game.title}</h3>
                <Badge tone={game.configFound ? 'ok' : 'neutral'}>
                  {game.configFound ? `Đã thấy ${game.file}` : `Chưa thấy ${game.file}`}
                </Badge>
              </div>

              <div className="mt-3 mb-4 space-y-1.5">
                {PRESET_LABELS.map((preset) => {
                  const busy = applying?.game === game.id && applying.preset === preset.id;
                  const active = !busy && game.activePreset === preset.id;
                  return (
                    <button
                      key={preset.id}
                      type="button"
                      aria-pressed={active}
                      aria-busy={busy}
                      disabled={applying !== null}
                      onClick={() => void applyPreset(game.id, preset.id)}
                      className={`flex w-full items-center justify-between gap-3 rounded-md px-3 py-2.5 text-left transition-colors disabled:cursor-default ${
                        active ? 'bg-brand text-white' : 'bg-raised enabled:hover:bg-line'
                      }`}
                    >
                      <span className="min-w-0">
                        <span className="block font-semibold">{preset.label}</span>
                        <span className={`block text-[13px] ${active ? 'text-white' : 'text-mute'}`}>
                          {preset.id === 'ultra_low' && game.id === 'teamfight_tactics'
                            ? 'Mức thấp nhất, dựng hình ở 75% độ phân giải'
                            : preset.desc}
                        </span>
                      </span>
                      <span
                        className={`flex shrink-0 items-center gap-1.5 text-[13px] font-semibold ${
                          active ? 'text-white' : 'text-brand-soft'
                        }`}
                      >
                        {busy && <LoaderCircle className="h-4 w-4 animate-spin" aria-hidden="true" />}
                        {active && <Check className="h-4 w-4" aria-hidden="true" />}
                        {busy ? 'Đang áp dụng' : active ? 'Đang dùng' : 'Áp dụng'}
                      </span>
                    </button>
                  );
                })}
                {failure?.game === game.id && (
                  <Notice tone="bad">Chưa áp dụng được. {failure.message}</Notice>
                )}
              </div>

              <div className="mt-auto flex flex-col items-start gap-3 border-t border-line pt-4">
                <div>
                  <p className="font-semibold">GPU rời hiệu năng cao</p>
                  <p
                    className={`text-[13px] ${
                      !game.exeFound ? 'text-mute' : game.highPerf ? 'text-ok' : 'text-warn'
                    }`}
                  >
                    {!game.exeFound
                      ? 'Chưa tìm thấy file .exe của game'
                      : game.highPerf
                        ? 'Đã gán GPU rời'
                        : 'Chưa gán'}
                  </p>
                </div>
                <Button
                  variant={game.exeFound && !game.highPerf ? 'primary' : 'secondary'}
                  disabled={!game.exeFound}
                  onClick={() => onApplyHighPerfGpu(game.id)}
                >
                  {game.highPerf ? 'Áp dụng lại' : 'Gán GPU rời'}
                </Button>
              </div>
            </div>
          ))}
        </div>
        <p className="mt-4 text-[13px] text-mute">
          Gán GPU rời có ích cho laptop hai card: Windows sẽ luôn dùng NVIDIA/AMD khi chạy game này.
        </p>
      </Section>

      <Section title="Thiết lập Windows">
        <SettingRow title="Game Mode" note="Ưu tiên tài nguyên CPU/GPU cho game đang chơi.">
          <Switch
            label="Game Mode"
            checked={overview?.gameModeEnabled ?? false}
            onChange={onToggleGameMode}
          />
        </SettingRow>
        <SettingRow
          title="Hiệu ứng trong suốt"
          note="Nên tắt trên máy yếu để giảm tải cho GPU."
          badge={overview?.transparencyEnabled === false && <Badge tone="ok">Đã tối ưu</Badge>}
        >
          <Switch
            label="Hiệu ứng trong suốt"
            checked={overview?.transparencyEnabled ?? true}
            onChange={onToggleTransparency}
          />
        </SettingRow>
        <SettingRow
          title="HAGS (GPU Scheduling)"
          note="App chỉ đọc mục này. Muốn đổi, vào Graphics Settings của Windows rồi khởi động lại máy."
        >
          {overview?.hagsEnabled === true ? (
            <Badge tone="ok">Đang bật</Badge>
          ) : overview?.hagsEnabled === false ? (
            <Badge tone="warn">Đang tắt, nên bật</Badge>
          ) : (
            <Badge>Không xác định</Badge>
          )}
        </SettingRow>
      </Section>
    </div>
  );
}
