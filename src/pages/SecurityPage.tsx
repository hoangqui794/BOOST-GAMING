import { Check, RotateCcw } from 'lucide-react';
import { Button, Code, Empty, PageHeader, Section, Table } from '../components/ui';
import { formatUnixTime } from '../lib/format';
import type { RollbackEntry } from '../types';

interface SecurityPageProps {
  snapshots: RollbackEntry[];
  whitelist: string[];
  onRestoreAll: () => void;
}

const SECURITY_PILLARS = [
  'Scoped unsafe Rust (#![deny(unsafe_code)]) — chỉ gọi Win32 trong 6 module cô lập (ram.rs, cleaner.rs, elevation.rs, fps.rs, gpu.rs & threads.rs)',
  'Capabilities tối thiểu — không cấp quyền shell, fs, http cho frontend',
  'Strict CSP (connect-src none, freezePrototype: true) chống XSS/rò rỉ dữ liệu',
  'Gọi trực tiếp System32 bằng path tuyệt đối + mảng tham số (zero command injection)',
  'Kiểm tra path containment + chặn symlink/junction khi dọn rác & backup config',
  'SQLite parameterized queries 100% — chống SQL injection & lưu audit log cục bộ',
  'Allow-list cứng SafeServiceId (services.rs) — khóa chặt không chạm anti-cheat/OS',
  'Cập nhật tự động ký số Ed25519 (tauri-plugin-updater) qua GitHub Releases',
];

export function SecurityPage({ snapshots, whitelist, onRestoreAll }: SecurityPageProps) {
  return (
    <div className="space-y-5">
      <PageHeader
        title="An toàn & hoàn tác"
        note="Các thiết lập app đã đổi đều có bản gốc để trả lại bất cứ lúc nào."
      >
        <Button variant="primary" onClick={onRestoreAll} disabled={snapshots.length === 0}>
          <RotateCcw className="h-4 w-4" aria-hidden="true" />
          Hoàn tác tất cả ({snapshots.length})
        </Button>
      </PageHeader>

      <Section title="Thay đổi đang áp dụng">
        {snapshots.length === 0 ? (
          <Empty>Chưa có thay đổi nào, hệ thống đang ở trạng thái gốc.</Empty>
        ) : (
          <Table head={['Nhóm', 'Khóa', 'Giá trị gốc', 'Đã áp dụng', 'Thời gian']}>
            {snapshots.map((s) => (
              <tr key={s.id}>
                <td className="font-semibold">{s.category}</td>
                <td className="font-mono text-xs break-all">{s.tweakKey}</td>
                <td className="font-mono text-xs break-all text-mute">{s.previousValue}</td>
                <td className="font-mono text-xs break-all">{s.appliedValue}</td>
                <td className="num whitespace-nowrap text-mute">{formatUnixTime(s.createdAtUnix)}</td>
              </tr>
            ))}
          </Table>
        )}
      </Section>

      <Section
        title="Tiến trình được bảo vệ"
        note={
          <>
            Danh sách khóa cứng trong <Code>whitelist.rs</Code>, giao diện không thể sửa hay bỏ qua.
            Dấu * nghĩa là mọi tên bắt đầu như vậy.
          </>
        }
      >
        <ul className="grid grid-cols-[repeat(auto-fill,minmax(210px,1fr))] gap-x-6 gap-y-1.5 font-mono text-[13px]">
          {whitelist.map((name) => (
            <li key={name} className="break-all">
              {name}
            </li>
          ))}
        </ul>
      </Section>

      <Section title="Các lớp bảo vệ trong app">
        <ul className="grid gap-x-8 gap-y-3 min-[860px]:grid-cols-2">
          {SECURITY_PILLARS.map((item) => (
            <li key={item} className="flex items-start gap-2.5 text-[13px]">
              <Check className="mt-0.5 h-4 w-4 shrink-0 text-ok" aria-hidden="true" />
              <span className="min-w-0">{item}</span>
            </li>
          ))}
        </ul>
      </Section>
    </div>
  );
}
