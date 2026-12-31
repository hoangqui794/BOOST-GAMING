import { Activity, Cpu, Download, Gauge, MonitorCog, RefreshCw, ShieldCheck, Wifi, Zap } from 'lucide-react';
import { APP_VERSION } from '../lib/updater';
import type { NavTab } from '../types';

interface SidebarProps {
  activeTab: NavTab;
  onSelectTab: (tab: NavTab) => void;
  activeGameCount: number;
  isDemoMode: boolean;
  availableVersion: string | null;
  checkingUpdate: boolean;
  updatingApp: boolean;
  onCheckUpdate: () => void;
  onInstallUpdate: () => void;
}

const NAV_ITEMS: Array<{ id: NavTab; label: string; Icon: typeof Activity }> = [
  { id: 'overview', label: 'Tổng quan', Icon: Activity },
  { id: 'performance', label: 'Hiệu năng', Icon: Gauge },
  { id: 'network', label: 'Mạng', Icon: Wifi },
  { id: 'graphics', label: 'Đồ họa game', Icon: MonitorCog },
  { id: 'optimizer', label: 'Tối ưu hệ thống', Icon: Cpu },
  { id: 'security', label: 'An toàn & hoàn tác', Icon: ShieldCheck },
];

export function Sidebar({
  activeTab,
  onSelectTab,
  activeGameCount,
  isDemoMode,
  availableVersion,
  checkingUpdate,
  updatingApp,
  onCheckUpdate,
  onInstallUpdate,
}: SidebarProps) {
  const updateLabel = availableVersion
    ? updatingApp
      ? 'Đang cập nhật...'
      : `Cập nhật v${availableVersion}`
    : checkingUpdate
      ? 'Đang kiểm tra...'
      : 'Kiểm tra cập nhật';

  return (
    <aside className="flex w-16 shrink-0 flex-col overflow-y-auto bg-brand p-3 text-white md:w-56">
      <div
        data-tauri-drag-region="deep"
        className="-mx-3 -mt-3 mb-5 flex items-center justify-center gap-2.5 pt-5 pb-2 select-none md:justify-start md:px-5"
      >
        <Zap className="h-7 w-7 shrink-0 fill-current" aria-hidden="true" />
        <div className="hidden md:block">
          <p className="font-display text-xl leading-none font-bold">RiotBoost</p>
          <p className="mt-1 text-xs text-white/85">Mã nguồn mở, v{APP_VERSION}</p>
        </div>
      </div>

      <nav aria-label="Điều hướng chính" className="space-y-1">
        {NAV_ITEMS.map(({ id, label, Icon }) => {
          const isActive = activeTab === id;
          return (
            <button
              key={id}
              type="button"
              title={label}
              aria-label={label}
              onClick={() => onSelectTab(id)}
              aria-current={isActive ? 'page' : undefined}
              className={`flex h-11 w-full items-center justify-center gap-3 rounded-md text-left font-semibold transition-colors focus-visible:outline-white md:justify-start md:px-3 ${
                isActive ? 'bg-white text-brand-deep' : 'text-white hover:bg-brand-deep'
              }`}
            >
              <Icon className="h-[18px] w-[18px] shrink-0" aria-hidden="true" />
              <span className="hidden truncate md:block">{label}</span>
            </button>
          );
        })}
      </nav>

      <div className="mt-auto space-y-3 pt-6">
        <div className="hidden space-y-2 px-2 text-[13px] leading-snug md:block">
          {activeGameCount > 0 && (
            <p className="font-semibold">Đang chạy {activeGameCount} game</p>
          )}
          {isDemoMode && <p className="font-semibold">Bản xem trước, số liệu là dữ liệu mẫu</p>}
          <p className="text-white/85">
            An toàn với Vanguard: không inject DLL, không hook đồ họa, không đụng process Riot.
          </p>
        </div>

        <button
          type="button"
          title={updateLabel}
          aria-label={updateLabel}
          onClick={availableVersion ? onInstallUpdate : onCheckUpdate}
          disabled={availableVersion ? updatingApp : checkingUpdate}
          className={`flex h-11 w-full items-center justify-center gap-2 rounded-md text-[13px] font-semibold transition-colors focus-visible:outline-white disabled:opacity-70 ${
            availableVersion
              ? 'bg-white text-brand-deep hover:bg-white/90'
              : 'bg-brand-deep text-white hover:bg-[#16339a]'
          }`}
        >
          {availableVersion ? (
            <Download className="h-4 w-4 shrink-0" aria-hidden="true" />
          ) : (
            <RefreshCw
              className={`h-4 w-4 shrink-0 ${checkingUpdate ? 'animate-spin' : ''}`}
              aria-hidden="true"
            />
          )}
          <span className="hidden md:inline">{updateLabel}</span>
        </button>
      </div>
    </aside>
  );
}
