import { useEffect, useState, type ReactNode } from 'react';
import { RefreshCw, Search, Sparkles, Trash2 } from 'lucide-react';
import {
  Badge,
  Button,
  Code,
  Empty,
  PageHeader,
  Section,
  SettingRow,
  Switch,
  Table,
} from '../components/ui';
import { formatBytes, formatPowerPlanLabel } from '../lib/format';
import type {
  AutomationSettings,
  AutomationStatus,
  CleanupTarget,
  JunkCategoryReport,
  OptimizerView,
  PowerPlanMode,
  PreviewChange,
  SafeServiceId,
  SafeServiceInfo,
  StartupAppEntry,
} from '../types';

interface OptimizerPageProps {
  view: OptimizerView;
  onViewChange: (view: OptimizerView) => void;
  loading: boolean;
  activePowerPlan: string | null;
  automation: AutomationStatus | null;
  trimming: boolean;
  previews: PreviewChange[];
  junkReports: JunkCategoryReport[];
  scanningJunk: boolean;
  cleaningJunk: boolean;
  startupApps: StartupAppEntry[];
  scanningStartup: boolean;
  safeServices: SafeServiceInfo[];
  isElevated: boolean;
  adminAction: ReactNode;
  autostart: boolean;
  onAutostart: (enabled: boolean) => void;
  alwaysAdmin: boolean;
  onAlwaysAdmin: (enabled: boolean) => void;
  onSwitchPowerPlan: (mode: PowerPlanMode) => void;
  onTrimRam: () => void;
  onUpdateAutomation: (settings: AutomationSettings) => void;
  onScanJunk: () => void;
  onCleanJunk: (targets: CleanupTarget[]) => void;
  onScanStartup: () => void;
  onRefreshServices: () => void;
  onToggleService: (id: SafeServiceId, running: boolean) => void;
}

// Labels match formatPowerPlanLabel(), which is how the active plan is recognised.
const POWER_MODES: Array<{ id: PowerPlanMode; label: string; desc: string }> = [
  { id: 'high_performance', label: 'High Performance', desc: 'Giữ xung CPU ổn định khi combat' },
  { id: 'balanced', label: 'Balanced', desc: 'Mặc định Windows, mát máy khi nghỉ' },
  { id: 'power_saver', label: 'Power Saver', desc: 'Tiết kiệm pin (không khuyên dùng khi chơi)' },
];

const VIEWS: Array<{ id: OptimizerView; label: string }> = [
  { id: 'auto', label: 'Tự động & nguồn điện' },
  { id: 'cleaner', label: 'Dọn rác' },
  { id: 'startup', label: 'Khởi động cùng Windows' },
  { id: 'services', label: 'Windows Service' },
  { id: 'commands', label: 'Lệnh sẽ chạy' },
];

const SERVICE_STATUS: Record<string, string> = {
  running: 'Đang chạy',
  stopped: 'Đã dừng',
  pending: 'Đang chuyển',
  not_installed: 'Không có',
};

const RAM_THRESHOLDS = [65, 75, 80, 85] as const;

export function OptimizerPage({
  view,
  onViewChange,
  loading,
  activePowerPlan,
  automation,
  trimming,
  previews,
  junkReports,
  scanningJunk,
  cleaningJunk,
  startupApps,
  scanningStartup,
  safeServices,
  isElevated,
  adminAction,
  autostart,
  onAutostart,
  alwaysAdmin,
  onAlwaysAdmin,
  onSwitchPowerPlan,
  onTrimRam,
  onUpdateAutomation,
  onScanJunk,
  onCleanJunk,
  onScanStartup,
  onRefreshServices,
  onToggleService,
}: OptimizerPageProps) {
  const settings = automation?.settings;
  const [selectedTargets, setSelectedTargets] = useState<CleanupTarget[]>([
    'user_temp',
    'windows_temp',
    'crash_dumps',
    'riot_logs',
  ]);
  const [confirmRecycle, setConfirmRecycle] = useState(false);

  useEffect(() => {
    if (junkReports.length === 0) return;
    setSelectedTargets(
      junkReports.filter((r) => r.recommendedDefault).map((r) => r.id),
    );
    setConfirmRecycle(false);
  }, [junkReports]);

  const patch = (partial: Partial<AutomationSettings>) => {
    if (!settings) return;
    onUpdateAutomation({ ...settings, ...partial });
  };

  const toggleTarget = (id: CleanupTarget) => {
    setConfirmRecycle(false);
    setSelectedTargets((prev) =>
      prev.includes(id) ? prev.filter((item) => item !== id) : [...prev, id],
    );
  };

  const selectedBytes = junkReports
    .filter((r) => selectedTargets.includes(r.id))
    .reduce((sum, r) => sum + r.bytes, 0);

  const recycleSelectedWithItems = junkReports.some(
    (r) => r.id === 'recycle_bin' && selectedTargets.includes('recycle_bin') && (r.fileCount > 0 || r.bytes > 0),
  );

  const handleCleanClick = () => {
    if (selectedTargets.length === 0) return;
    if (recycleSelectedWithItems && !confirmRecycle) {
      setConfirmRecycle(true);
      return;
    }
    setConfirmRecycle(false);
    onCleanJunk(selectedTargets);
  };

  const activePlanLabel = formatPowerPlanLabel(activePowerPlan);

  return (
    <div className="space-y-5">
      <PageHeader
        title="Tối ưu hệ thống"
        note="Tự động hóa khi vào game, dọn rác và quản lý những gì chạy ngầm."
      />

      <div role="group" aria-label="Nhóm công cụ" className="flex flex-wrap gap-1 rounded-lg bg-panel p-1">
        {VIEWS.map((v) => (
          <button
            key={v.id}
            type="button"
            aria-pressed={view === v.id}
            onClick={() => onViewChange(v.id)}
            className={`h-10 rounded-md px-3.5 text-[13px] font-semibold transition-colors ${
              view === v.id ? 'bg-brand text-white' : 'text-mute hover:bg-raised hover:text-ink'
            }`}
          >
            {v.label}
          </button>
        ))}
      </div>

      {view === 'auto' && !settings &&
        (loading ? (
          <div className="h-56 animate-pulse rounded-lg bg-panel" />
        ) : (
          <Section title="Tự động hóa">
            <Empty>
              Chưa đọc được cấu hình tự động hóa. Bấm Làm mới ở trang Tổng quan để thử lại.
            </Empty>
          </Section>
        ))}

      {view === 'auto' && (
        <Section title="Cách app khởi động" actions={adminAction}>
          <SettingRow
            title="Chạy cùng Windows"
            note="App chờ sẵn dưới khay hệ thống để tự tăng tốc khi bạn mở game, không hiện cửa sổ."
          >
            <Switch label="Chạy cùng Windows" checked={autostart} onChange={onAutostart} />
          </SettingRow>
          <SettingRow
            title="Luôn mở bằng quyền Admin"
            note={
              autostart
                ? 'Windows hỏi một lần mỗi khi mở app. Bật cùng mục trên thì mỗi lần bật máy đều bị hỏi.'
                : 'Windows hỏi một lần mỗi khi mở app, sau đó DNS, QoS, TCP và Windows Service dùng được ngay.'
            }
          >
            <Switch
              label="Luôn mở bằng quyền Admin"
              checked={alwaysAdmin}
              onChange={onAlwaysAdmin}
            />
          </SettingRow>
        </Section>
      )}

      {view === 'auto' && settings && (
        <>
          <Section
            title="Khi vào game"
            note="Áp dụng cho mọi game trong mục Game trong máy ở trang Tổng quan."
          >
            <SettingRow
              title="Auto-Boost"
              note="Tăng Power Plan, tắt hiệu ứng trong suốt và dọn RAM khi mở game, tự hoàn tác khi thoát."
            >
              <Switch
                label="Auto-Boost khi vào game"
                checked={settings.autoBoostEnabled}
                onChange={(v) => patch({ autoBoostEnabled: v })}
              />
            </SettingRow>
            <SettingRow
              title="Tạm dừng service thừa"
              badge={!isElevated && <Badge tone="warn">Cần Admin</Badge>}
              note="Dừng WSearch, BITS, DiagTrack, WerSvc khi mở game và bật lại khi thoát."
            >
              <Switch
                label="Tạm dừng service thừa khi vào game"
                checked={settings.autoPauseServicesOnGame}
                onChange={(v) => patch({ autoPauseServicesOnGame: v })}
              />
            </SettingRow>
            <SettingRow
              title="Ẩn xuống khay hệ thống"
              note="Ẩn cửa sổ ZapBoost khi vào trận để gần như không tốn CPU."
            >
              <Switch
                label="Ẩn xuống khay hệ thống khi vào game"
                checked={settings.autoHideOnGame}
                onChange={(v) => patch({ autoHideOnGame: v })}
              />
            </SettingRow>
          </Section>

          <Section
            title="Tự động dọn RAM"
            note={`Đã tự dọn ${automation.totalAutoRamCleans} lần.`}
            actions={
              <Button variant="primary" onClick={onTrimRam} disabled={trimming}>
                <Sparkles
                  className={`h-4 w-4 ${trimming ? 'animate-spin' : ''}`}
                  aria-hidden="true"
                />
                {trimming ? 'Đang dọn...' : 'Dọn RAM ngay'}
              </Button>
            }
          >
            <SettingRow
              title="Dọn khi RAM chạm ngưỡng"
              note={`Mỗi lần dọn cách nhau ít nhất ${settings.ramCooldownSecs} giây. Nếu RAM đầy lại ngay thì app chờ lâu dần, tối đa 1 giờ. Tắt thì chỉ dọn thủ công.`}
            >
              <Switch
                label="Tự động dọn RAM"
                checked={settings.autoRamCleanEnabled}
                onChange={(v) => patch({ autoRamCleanEnabled: v })}
              />
            </SettingRow>
            <SettingRow title="Ngưỡng RAM" note="Đặt càng thấp thì dọn càng thường xuyên.">
              <div role="group" aria-label="Ngưỡng tự dọn RAM" className="flex gap-1">
                {RAM_THRESHOLDS.map((th) => (
                  <button
                    key={th}
                    type="button"
                    aria-pressed={settings.ramThresholdPercent === th}
                    onClick={() => patch({ ramThresholdPercent: th })}
                    className={`num h-10 rounded-md px-3 text-[15px] transition-colors ${
                      settings.ramThresholdPercent === th
                        ? 'bg-brand text-white'
                        : 'bg-raised text-ink hover:bg-line'
                    }`}
                  >
                    {th}%
                  </button>
                ))}
              </div>
            </SettingRow>
            <SettingRow
              title="Chống khựng trong trận"
              note="Khi đang chơi, không dọn RAM trừ khi còn trống dưới 1 GB. Dọn giữa trận dễ gây khựng."
            >
              <Switch
                label="Chống khựng trong trận"
                checked={settings.inGameSmartCooldown}
                onChange={(v) => patch({ inGameSmartCooldown: v })}
              />
            </SettingRow>
          </Section>
        </>
      )}

      {view === 'auto' && (
        <Section title="Power Plan" note={`Đang dùng: ${activePlanLabel}`}>
          <div className="grid gap-2 min-[860px]:grid-cols-3">
            {POWER_MODES.map((mode) => {
              const active = mode.label === activePlanLabel;
              return (
                <button
                  key={mode.id}
                  type="button"
                  aria-pressed={active}
                  onClick={() => onSwitchPowerPlan(mode.id)}
                  className={`rounded-md px-4 py-3 text-left transition-colors ${
                    active ? 'bg-brand text-white' : 'bg-raised hover:bg-line'
                  }`}
                >
                  <span className="block font-semibold">{mode.label}</span>
                  <span className={`block text-[13px] ${active ? 'text-white' : 'text-mute'}`}>
                    {mode.desc}
                  </span>
                </button>
              );
            })}
          </div>
        </Section>
      )}

      {view === 'cleaner' && (
        <Section
          title="Dọn rác hệ thống"
          note="Quét để xem dung lượng từng nhóm trước, rồi chọn mục muốn dọn."
          actions={
            <>
              <Button
                variant={junkReports.length === 0 ? 'primary' : 'secondary'}
                onClick={onScanJunk}
                disabled={scanningJunk || cleaningJunk}
              >
                <Search
                  className={`h-4 w-4 ${scanningJunk ? 'animate-pulse' : ''}`}
                  aria-hidden="true"
                />
                {scanningJunk ? 'Đang quét...' : junkReports.length === 0 ? 'Quét rác' : 'Quét lại'}
              </Button>
              {junkReports.length > 0 && (
                <Button
                  variant={confirmRecycle ? 'danger' : 'primary'}
                  onClick={handleCleanClick}
                  disabled={cleaningJunk || scanningJunk || selectedTargets.length === 0}
                >
                  <Trash2 className="h-4 w-4" aria-hidden="true" />
                  {cleaningJunk
                    ? 'Đang dọn...'
                    : confirmRecycle
                      ? 'Xác nhận xóa cả Thùng rác?'
                      : `Dọn ${formatBytes(selectedBytes)}`}
                </Button>
              )}
            </>
          }
        >
          {junkReports.length === 0 ? (
            <Empty>
              Chưa quét. App sẽ xem %TEMP%, {'Windows\\Temp'}, Thùng rác, Crash Dumps, log Riot và Shader
              Cache.
            </Empty>
          ) : (
            <div>
              {junkReports.map((item) => (
                <label
                  key={item.id}
                  className="flex cursor-pointer items-start gap-3.5 border-t border-line py-3 first:border-t-0 first:pt-0"
                >
                  <input
                    type="checkbox"
                    checked={selectedTargets.includes(item.id)}
                    onChange={() => toggleTarget(item.id)}
                    className="mt-0.5 h-[18px] w-[18px] shrink-0 accent-brand-hover"
                  />
                  <span className="min-w-0 flex-1">
                    <span className="flex flex-wrap items-center gap-2">
                      <span className="font-semibold">{item.label}</span>
                      {item.requiresGameClosed && <Badge>Cần đóng game</Badge>}
                    </span>
                    <span className="block text-[13px] text-mute">{item.description}</span>
                    {item.warning && (
                      <span className="block text-[13px] text-warn">{item.warning}</span>
                    )}
                  </span>
                  <span className="shrink-0 text-right">
                    <span className="num block text-lg leading-tight font-semibold">
                      {formatBytes(item.bytes)}
                    </span>
                    <span className="block text-[13px] text-mute">{item.fileCount} mục</span>
                  </span>
                </label>
              ))}
            </div>
          )}
          <p className="mt-4 max-w-[80ch] text-[13px] text-mute">
            ZapBoost không xóa Windows Prefetch (xóa đi làm app và game mở chậm hơn), không chạm
            cookie, mật khẩu hay phiên đăng nhập trình duyệt.
          </p>
        </Section>
      )}

      {view === 'startup' && (
        <Section
          title="App khởi động cùng Windows"
          note="Chỉ đọc từ Registry, không thay đổi gì. Muốn tắt app nào, mở Task Manager → Startup Apps."
          actions={
            <Button
              variant={startupApps.length === 0 ? 'primary' : 'secondary'}
              onClick={onScanStartup}
              disabled={scanningStartup}
            >
              <Search
                className={`h-4 w-4 ${scanningStartup ? 'animate-pulse' : ''}`}
                aria-hidden="true"
              />
              {scanningStartup ? 'Đang quét...' : startupApps.length === 0 ? 'Quét' : 'Quét lại'}
            </Button>
          }
        >
          {startupApps.length === 0 ? (
            <Empty>Chưa quét. Bấm Quét để xem app nào tự chạy khi bật máy.</Empty>
          ) : (
            <Table head={['Ứng dụng', 'Phạm vi', 'Đánh giá', 'Lệnh']}>
              {startupApps.map((app) => (
                <tr key={`${app.scope}-${app.name}`}>
                  <td className="font-semibold">{app.name}</td>
                  <td className="text-mute">{app.scope}</td>
                  <td>
                    {app.heavyHint ? (
                      <Badge tone="warn">Nặng RAM khi mở máy</Badge>
                    ) : (
                      <span className="text-mute">Bình thường</span>
                    )}
                  </td>
                  <td className="max-w-xs truncate font-mono text-xs text-mute" title={app.command}>
                    {app.command}
                  </td>
                </tr>
              ))}
            </Table>
          )}
        </Section>
      )}

      {view === 'services' && (
        <Section
          title="Windows Service"
          note="Chỉ gồm 7 service không cần thiết khi chơi game, luôn có bản lưu để bật lại. Nếu cần, Windows sẽ hỏi quyền Admin khi bạn bấm."
          actions={
            <>
              <Button onClick={onRefreshServices}>
                <RefreshCw className="h-4 w-4" aria-hidden="true" />
                Làm mới
              </Button>
            </>
          }
        >
          {safeServices.length === 0 ? (
            <Empty>Chưa đọc được trạng thái service. Bấm Làm mới để thử lại.</Empty>
          ) : (
            <Table head={['Service', 'Tác dụng', 'Trạng thái', '']}>
              {safeServices.map((svc) => {
                const isRunning = svc.status === 'running';
                return (
                  <tr key={svc.id}>
                    <td>
                      <p className="font-semibold">{svc.displayName}</p>
                      <p className="text-mute">
                        {svc.serviceName}
                        {svc.autoPauseRecommended && ', tự dừng khi vào game'}
                      </p>
                    </td>
                    <td className="text-mute">{svc.description}</td>
                    <td>
                      <Badge tone={isRunning ? 'ok' : 'neutral'}>
                        {SERVICE_STATUS[svc.status] ?? 'Chưa rõ'}
                      </Badge>
                    </td>
                    <td className="text-right">
                      <Button
                        size="sm"
                        variant={isRunning ? 'secondary' : 'primary'}
                        disabled={svc.status === 'not_installed' || svc.status === 'pending'}
                        onClick={() => onToggleService(svc.id, !isRunning)}
                        aria-label={`${isRunning ? 'Tạm dừng' : 'Bật lại'} ${svc.displayName}`}
                      >
                        {isRunning ? 'Tạm dừng' : 'Bật lại'}
                      </Button>
                    </td>
                  </tr>
                );
              })}
            </Table>
          )}
          <p className="mt-4 max-w-[80ch] text-[13px] text-mute">
            Danh sách khóa cứng, không bao giờ chạm <Code>vgc</Code> (Vanguard), <Code>WinDefend</Code>,{' '}
            <Code>Dhcp</Code>, Wi-Fi hay âm thanh Windows.
          </p>
        </Section>
      )}

      {view === 'commands' && (
        <Section
          title="Lệnh sẽ chạy"
          note="Các lệnh và khóa Registry chính mà app tác động, để bạn xem trước khi bấm."
        >
          <Table head={['Nhóm', 'Lệnh hoặc nơi tác động', 'Mô tả', 'Quyền']}>
            {previews.map((p, idx) => (
              <tr key={`${p.category}-${idx}`}>
                <td className="font-semibold">{p.category}</td>
                <td className="font-mono text-xs break-words">{p.target}</td>
                <td className="text-mute">{p.action}</td>
                <td>
                  <Badge tone={p.requiresAdmin ? 'warn' : 'neutral'}>
                    {p.requiresAdmin ? 'Admin' : 'Thường'}
                  </Badge>
                </td>
              </tr>
            ))}
          </Table>
        </Section>
      )}
    </div>
  );
}
