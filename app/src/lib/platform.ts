// Window integration that only exists inside Tauri. In the browser (dev server, tests) these are
// no-ops, so the shell can call them unconditionally.
import { inTauri } from './ipc';

/** Brings the window to the front after `relay open`. Needs `core:window:allow-set-focus`. */
export async function focusWindow(): Promise<void> {
  if (!inTauri()) {
    return;
  }
  try {
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    await getCurrentWindow().setFocus();
  } catch {
    // Without the permission the window still opens the folder; focus is a convenience.
  }
}

/**
 * Settings › Appearance › Theme for the native parts of the window (title bar, scroll bars,
 * dialogs); `null` follows the system. Needs `core:window:allow-set-theme`.
 */
export async function setWindowTheme(theme: 'light' | 'dark' | null): Promise<void> {
  if (!inTauri()) {
    return;
  }
  try {
    const { getCurrentWindow } = await import('@tauri-apps/api/window');
    await getCurrentWindow().setTheme(theme);
  } catch {
    // The webview tokens already follow the setting; the native chrome is a refinement.
  }
}

export type DropEvent = { type: 'enter' } | { type: 'leave' } | { type: 'drop'; paths: string[] };

/**
 * Dropped folders and files with their paths. Only Tauri reports paths; a browser `File` has
 * none, so this returns `null` there and the drop zone stays hidden.
 */
export async function listenForDrops(handler: (event: DropEvent) => void): Promise<(() => void) | null> {
  if (!inTauri()) {
    return null;
  }
  const { getCurrentWebview } = await import('@tauri-apps/api/webview');
  return getCurrentWebview().onDragDropEvent(({ payload }) => {
    if (payload.type === 'enter') {
      handler({ type: 'enter' });
    } else if (payload.type === 'drop') {
      handler({ type: 'drop', paths: payload.paths });
    } else if (payload.type === 'leave') {
      handler({ type: 'leave' });
    }
  });
}
