import { relaunch } from '@tauri-apps/plugin-process';
import { check, type Update } from '@tauri-apps/plugin-updater';
import { isTauriRuntime } from './ipc';

export const APP_VERSION = '0.5.2';

export interface UpdateInfo {
  version: string;
  body: string | null;
  date: string | null;
}

export interface UpdateProgress {
  downloadedBytes: number;
  totalBytes: number | null;
  percent: number | null;
}

export interface PendingUpdate {
  update: Update;
  info: UpdateInfo;
}

/**
 * Checks GitHub Releases (`latest.json`) for a newer Ed25519-signed RiotBoost build.
 * WebView CSP remains `connect-src 'none'`; network I/O runs strictly in Rust.
 */
export async function checkForAppUpdate(): Promise<PendingUpdate | null> {
  if (!isTauriRuntime()) return null;
  const update = await check();
  if (!update) return null;
  return {
    update,
    info: {
      version: update.version,
      body: update.body ?? null,
      date: update.date ?? null,
    },
  };
}

/**
 * Downloads, cryptographically verifies (Ed25519), installs the update, and relaunches.
 */
export async function installAppUpdate(
  update: Update,
  onProgress: (progress: UpdateProgress) => void,
): Promise<void> {
  let totalBytes: number | null = null;
  let downloadedBytes = 0;

  await update.downloadAndInstall((event) => {
    if (event.event === 'Started') {
      totalBytes = event.data.contentLength ?? null;
      downloadedBytes = 0;
      onProgress({ downloadedBytes, totalBytes, percent: totalBytes ? 0 : null });
    } else if (event.event === 'Progress') {
      downloadedBytes += event.data.chunkLength;
      const percent =
        totalBytes && totalBytes > 0
          ? Math.min(100, Math.round((downloadedBytes / totalBytes) * 100))
          : null;
      onProgress({ downloadedBytes, totalBytes, percent });
    } else if (event.event === 'Finished') {
      onProgress({ downloadedBytes, totalBytes, percent: 100 });
    }
  });

  await relaunch();
}
