import { Lock, RotateCcw, ShieldCheck } from 'lucide-react';
import { formatUnixTime } from '../lib/format';
import type { RollbackEntry } from '../types';

interface SecurityPageProps {
  snapshots: RollbackEntry[];
  whitelist: string[];
  onRestoreAll: () => void;
}

const SECURITY_PILLARS = [
  'Scoped unsafe Rust (#![deny(unsafe_code)]) — chỉ 2 hàm Win32 cô lập (ram.rs & cleaner.rs)',
  'Capabilities tối thiểu — không cấp quyền shell, fs, http cho frontend',
  'Strict CSP (connect-src none, freezePrototype: true) chống XSS/rò rỉ dữ liệu',
  'Gọi trực tiếp System32 bằng path tuyệt đối + mảng tham số (zero command injection)',
  'Kiểm tra path containment + chặn symlink/junction khi dọn rác & backup config',
  'SQLite parameterized queries 100% — chống SQL injection & lưu audit log cục bộ',
];

export function SecurityPage({ snapshots, whitelist, onRestoreAll }: SecurityPageProps) {
  return (
    <div className="space-y-6">
      <div className="flex flex-wrap items-center justify-between gap-3">
        <div>
          <h1 className="text-2xl font-bold tracking-tight text-white">An toàn & Rollback</h1>
          <p className="mt-1 text-sm text-slate-400">
            Kiến trúc bảo mật phòng thủ nhiều lớp và lịch sử snapshot để hoàn tác về mặc định bất cứ lúc nào.
          </p>
        </div>
        <button
          type="button"
          onClick={onRestoreAll}
          disabled={snapshots.length === 0}
          className="inline-flex min-h-[44px] items-center gap-2 rounded-lg bg-blue-600 px-4 py-2 text-sm font-medium text-white shadow-sm transition-all duration-200 hover:bg-blue-500 active:scale-[0.98] disabled:cursor-not-allowed disabled:opacity-50"
        >
          <RotateCcw className="h-4 w-4" aria-hidden="true" />
          Hoàn tác tất cả ({snapshots.length})
        </button>
      </div>

      <section className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md">
        <div className="flex items-center gap-2">
          <Lock className="h-5 w-5 text-emerald-400" aria-hidden="true" />
          <h2 className="text-lg font-semibold tracking-tight text-slate-100">
            Kiến trúc chống tấn công (Defense-in-Depth)
          </h2>
        </div>
        <ul className="mt-4 grid grid-cols-1 gap-2.5 md:grid-cols-2">
          {SECURITY_PILLARS.map((item) => (
            <li
              key={item}
              className="flex items-start gap-2.5 rounded-lg border border-slate-800/80 bg-slate-950/60 p-3 text-xs leading-relaxed text-slate-300"
            >
              <ShieldCheck className="mt-0.5 h-4 w-4 shrink-0 text-emerald-400" aria-hidden="true" />
              <span>{item}</span>
            </li>
          ))}
        </ul>
      </section>

      <section className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md">
        <h2 className="text-lg font-semibold tracking-tight text-slate-100">
          Snapshot đang hoạt động (có thể khôi phục)
        </h2>
        {snapshots.length === 0 ? (
          <p className="mt-4 rounded-xl border border-dashed border-slate-700/80 p-6 text-center text-sm text-slate-400">
            Chưa có thay đổi nào đang áp dụng — hệ thống đang ở trạng thái gốc.
          </p>
        ) : (
          <div className="mt-4 overflow-x-auto">
            <table className="w-full text-left text-sm">
              <thead>
                <tr className="border-b border-slate-800/80 text-xs text-slate-400">
                  <th className="pb-2.5 font-medium">Nhóm</th>
                  <th className="pb-2.5 font-medium">Khóa</th>
                  <th className="pb-2.5 font-medium">Giá trị gốc</th>
                  <th className="pb-2.5 font-medium">Đã áp dụng</th>
                  <th className="pb-2.5 font-medium">Thời gian</th>
                </tr>
              </thead>
              <tbody className="divide-y divide-slate-800/60 text-xs text-slate-300">
                {snapshots.map((s) => (
                  <tr key={s.id}>
                    <td className="py-2.5 pr-3 font-medium text-white">{s.category}</td>
                    <td className="py-2.5 pr-3 font-mono text-blue-300">{s.tweakKey}</td>
                    <td className="py-2.5 pr-3 font-mono">{s.previousValue}</td>
                    <td className="py-2.5 pr-3 font-mono text-emerald-300">{s.appliedValue}</td>
                    <td className="py-2.5 text-slate-400">{formatUnixTime(s.createdAtUnix)}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
      </section>

      <section className="rounded-xl border border-slate-800/80 bg-slate-900/60 p-5 backdrop-blur-md">
        <h2 className="text-lg font-semibold tracking-tight text-slate-100">
          Danh sách process bất biến (Compile-Time Protected Blacklist)
        </h2>
        <p className="mt-1 text-xs text-slate-400">
          Các tiến trình dưới đây được khóa cứng trong mã nguồn Rust (
          <code className="rounded bg-slate-800 px-1.5 py-0.5 font-mono text-slate-200">
            whitelist.rs
          </code>
          ) — frontend không thể sửa đổi hoặc bỏ qua.
        </p>
        <div className="mt-4 flex flex-wrap gap-2">
          {whitelist.map((name) => (
            <span
              key={name}
              className="rounded-full border border-slate-700 bg-slate-950/70 px-3 py-1 font-mono text-xs text-slate-200"
            >
              {name}
            </span>
          ))}
        </div>
      </section>
    </div>
  );
}
