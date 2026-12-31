import { useState } from 'react';
import { LoaderCircle } from 'lucide-react';
import { Button, Notice } from './ui';

interface FpsCapNoticeProps {
  cap: number;
  target: number;
  /** Resolves to the failure message, or null when the limit was raised. */
  onRaise: () => Promise<string | null>;
}

export function FpsCapNotice({ cap, target, onRaise }: FpsCapNoticeProps) {
  const [busy, setBusy] = useState(false);
  const [failure, setFailure] = useState<string | null>(null);

  const raise = async () => {
    setFailure(null);
    setBusy(true);
    setFailure(await onRaise());
    setBusy(false);
  };

  return (
    <div className="rounded-lg bg-panel p-5">
      <div className="flex flex-wrap items-center justify-between gap-x-6 gap-y-3">
        <div className="min-w-0 flex-1 basis-72">
          <p className="text-lg leading-snug font-semibold text-warn">
            TFT đang bị giới hạn ở {cap} FPS
          </p>
          <p className="text-[13px] text-mute">
            Màn hình của bạn hiển thị được nhiều hơn. File gốc được sao lưu, cần thoát TFT trước khi
            nâng.
          </p>
        </div>
        <Button variant="primary" onClick={() => void raise()} disabled={busy} aria-busy={busy}>
          {busy && <LoaderCircle className="h-4 w-4 animate-spin" aria-hidden="true" />}
          {busy ? 'Đang nâng' : `Nâng lên ${target} FPS`}
        </Button>
      </div>
      {failure && (
        <div className="mt-3">
          <Notice tone="bad">Chưa nâng được. {failure}</Notice>
        </div>
      )}
    </div>
  );
}
