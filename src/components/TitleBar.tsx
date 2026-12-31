import { useEffect, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import { isTauriRuntime } from '../lib/ipc';

const BUTTON =
  'flex h-full w-[46px] items-center justify-center text-mute transition-colors focus-visible:-outline-offset-2';

/** 10px glyphs drawn on whole pixels so they stay as crisp as the native Windows ones. */
function Glyph({ d }: { d: string }) {
  return (
    <svg viewBox="0 0 10 10" className="h-2.5 w-2.5" fill="none" stroke="currentColor" aria-hidden="true">
      <path d={d} />
    </svg>
  );
}

/** Replaces the native title bar: an empty drag strip plus the three window buttons. */
export function TitleBar() {
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    const win = getCurrentWindow();
    let disposed = false;
    let unlisten: (() => void) | undefined;

    const sync = () => {
      void win
        .isMaximized()
        .then((value) => {
          if (!disposed) setMaximized(value);
        })
        .catch(() => {});
    };

    sync();
    void win
      .onResized(sync)
      .then((stop) => {
        if (disposed) stop();
        else unlisten = stop;
      })
      .catch(() => {});

    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const run = (action: 'minimize' | 'toggleMaximize' | 'close') => {
    if (!isTauriRuntime()) return;
    void getCurrentWindow()[action]().catch(() => {});
  };

  return (
    <div data-tauri-drag-region className="flex h-9 shrink-0 justify-end select-none">
      <button
        type="button"
        title="Thu nhỏ"
        aria-label="Thu nhỏ"
        onClick={() => run('minimize')}
        className={`${BUTTON} hover:bg-raised hover:text-ink`}
      >
        <Glyph d="M0 5.5H10" />
      </button>
      <button
        type="button"
        title={maximized ? 'Khôi phục kích thước' : 'Phóng to'}
        aria-label={maximized ? 'Khôi phục kích thước' : 'Phóng to'}
        onClick={() => run('toggleMaximize')}
        className={`${BUTTON} hover:bg-raised hover:text-ink`}
      >
        <Glyph d={maximized ? 'M0.5 2.5H7.5V9.5H0.5ZM2.5 2.5V0.5H9.5V7.5H7.5' : 'M0.5 0.5H9.5V9.5H0.5Z'} />
      </button>
      {/* lib.rs turns a close request into "hide to tray", so say so. */}
      <button
        type="button"
        title="Đóng (vẫn chạy ở khay hệ thống)"
        aria-label="Đóng, app vẫn chạy ở khay hệ thống"
        onClick={() => run('close')}
        className={`${BUTTON} hover:bg-danger hover:text-white`}
      >
        <Glyph d="M0.5 0.5L9.5 9.5M9.5 0.5L0.5 9.5" />
      </button>
    </div>
  );
}
