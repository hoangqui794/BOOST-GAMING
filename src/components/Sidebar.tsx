import {
  Activity,
  Cpu,
  Download,
  Gauge,
  MonitorCog,
  RefreshCw,
  ShieldCheck,
  Wifi,
} from 'lucide-react';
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

const NAV_ITEMS: Array<{
  id: NavTab;
  label: string;
  description: string;
  Icon: typeof Activity;
}> = [
  { id: 'overview', label: 'Tổng quan', description: 'CPU, RAM & game Riot', Icon: Activity },
  { id: 'network', label: 'Boost Mạng', description: 'DNS, Ping & Jitter', Icon: Wifi },
  { id: 'graphics', label: 'Đồ họa Game', description: 'GPU, Hz & Preset', Icon: MonitorCog },
  { id: 'optimizer', label: 'Tối ưu Hệ thống', description: 'Power Plan & dọn rác', Icon: Cpu },
  { id: 'security', label: 'An toàn & Rollback', description: 'Whitelist Vanguard', Icon: ShieldCheck },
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
  return (
    <aside className="flex w-full flex-col border-b border-slate-800/80 bg-slate-900/60 p-4 backdrop-blur-md lg:sticky lg:top-0 lg:h-screen lg:w-64 lg:border-r lg:border-b-0">
      <div className="mb-6 flex items-center gap-3 px-2">
        <div className="flex h-10 w-10 items-center justify-center rounded-xl bg-blue-600 shadow-sm">
          <Gauge className="h-5 w-5 text-white" aria-hidden="true" />
        </div>
        <div>
          <p className="text-base font-bold tracking-tight text-white">RiotBoost</p>
          <p className="text-xs text-slate-400">Open-Source · v{APP_VERSION}</p>
        </div>
      </div>

      <nav aria-label="Điều hướng chính" className="grid grid-cols-2 gap-1.5 sm:grid-cols-3 lg:grid-cols-1">
        {NAV_ITEMS.map(({ id, label, description, Icon }) => {
          const isActive = activeTab === id;
          return (
            <button
              key={id}
              type="button"
              onClick={() => onSelectTab(id)}
              aria-current={isActive ? 'page' : undefined}
              className={`flex min-h-[44px] w-full items-center gap-3 rounded-lg px-3 py-2.5 text-left transition-all duration-200 ${
                isActive
                  ? 'border border-blue-500/30 bg-blue-600/15 text-blue-300 shadow-sm'
                  : 'border border-transparent text-slate-300 hover:bg-slate-800/60 hover:text-white'
              }`}
            >
              <Icon className="h-4 w-4 shrink-0" aria-hidden="true" />
              <div className="min-w-0">
                <p className="truncate text-sm font-medium">{label}</p>
                <p className="hidden truncate text-xs text-slate-400 lg:block">{description}</p>
              </div>
            </button>
          );
        })}
      </nav>

      <div className="mt-4 space-y-2.5 lg:mt-auto lg:pt-6">
        <div className="hidden rounded-xl border border-slate-800/80 bg-slate-950/60 p-3.5 lg:block">
          <div className="flex items-center justify-between gap-2">
            <span className="text-xs font-medium text-slate-300">Vanguard Safe</span>
            <span className="rounded-full border border-emerald-500/20 bg-emerald-500/10 px-2.5 py-0.5 text-xs font-semibold text-emerald-400">
              OS-Only
            </span>
          </div>
          <p className="mt-2 text-xs leading-relaxed text-slate-400">
            Không inject DLL, không hook đồ họa, không đụng process Riot.
          </p>
          {activeGameCount > 0 && (
            <p className="mt-2 rounded-lg border border-emerald-500/20 bg-emerald-500/10 px-2.5 py-1 text-xs font-medium text-emerald-300">
              Đang phát hiện {activeGameCount} game Riot chạy
            </p>
          )}
          {isDemoMode && (
            <p className="mt-2 rounded-lg border border-amber-500/20 bg-amber-500/10 px-2.5 py-1 text-xs font-medium text-amber-300">
              Chế độ xem trước UI (Browser)
            </p>
          )}
        </div>

        {availableVersion ? (
          <button
            type="button"
            onClick={onInstallUpdate}
            disabled={updatingApp}
            className="inline-flex min-h-[44px] w-full items-center justify-center gap-2 rounded-lg bg-emerald-600 px-3 py-2 text-xs font-semibold text-white shadow-sm transition-all hover:bg-emerald-500 disabled:opacity-60"
          >
            <Download className="h-4 w-4 shrink-0" aria-hidden="true" />
            {updatingApp ? 'Đang cập nhật...' : `Cập nhật v${availableVersion}`}
          </button>
        ) : (
          <button
            type="button"
            onClick={onCheckUpdate}
            disabled={checkingUpdate}
            className="inline-flex min-h-[44px] w-full items-center justify-center gap-2 rounded-lg border border-slate-700 bg-transparent px-3 py-2 text-xs font-medium text-slate-300 transition-all hover:bg-slate-800/60 hover:text-white disabled:opacity-60"
          >
            <RefreshCw
              className={`h-3.5 w-3.5 shrink-0 ${checkingUpdate ? 'animate-spin' : ''}`}
              aria-hidden="true"
            />
            {checkingUpdate ? 'Đang kiểm tra...' : 'Kiểm tra cập nhật'}
          </button>
        )}
      </div>
    </aside>
  );
}
