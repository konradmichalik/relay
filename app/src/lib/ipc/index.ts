// The IPC the app uses: the Tauri client inside the app, the in-memory mock in a plain browser
// (Vite dev server) and in tests.
import type { Ipc } from './contract';
import { tauriIpc } from './client';
import { MockIpc } from './mock';

export function inTauri(): boolean {
  return typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;
}

export const ipc: Ipc = inTauri() ? tauriIpc : new MockIpc({ seedHistory: true });

export type * from './contract';
