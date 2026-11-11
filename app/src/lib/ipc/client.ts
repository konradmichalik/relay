// `Ipc` over Tauri: one `invoke` per command (`src-tauri/src/commands/`), run events through a
// `Channel`, workspace and menu events through `listen`. Contract and errors in docs/ipc.md.
import { Channel, convertFileSrc, invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { Ipc, RunEvent, StartResult } from './contract';

/** Emitted by the workspace watcher; kept in sync with `WORKSPACE_EVENT` in `src-tauri/src/commands/workspace.rs`. */
export const WORKSPACE_EVENT = 'workspace-event';
/** Emitted by native menu items; kept in sync with `MENU_EVENT` in `src-tauri/src/menu.rs`. */
export const MENU_EVENT = 'menu';
const BODY_PROTOCOL = 'relay-body';

function channel(onEvent: (event: RunEvent) => void): Channel<RunEvent> {
  const events = new Channel<RunEvent>();
  events.onmessage = onEvent;
  return events;
}

/** `kind/a/b`, the path the `relay-body` protocol handler parses (see `body_protocol.rs`). */
export function bodyPath(source: { runId: string; requestId: string } | { historyKey: string; entryId: string }): string {
  return 'runId' in source ? `run/${source.runId}/${source.requestId}` : `history/${source.entryId}/${source.historyKey}`;
}

export const tauriIpc: Ipc = {
  openWorkspace: (root) => invoke('open_workspace', { root }),
  pickFolder: () => invoke('pick_folder'),
  readFile: (path) => invoke('read_file', { path }),
  saveFile: (path, text, baseHash) => invoke('save_file', { path, text, baseHash }),
  outline: (path, text) => invoke('outline', { path, text }),
  externalChange: (baseHash, dirty, path) => invoke('external_change', { baseHash, dirty, path }),
  send: (request, onEvent) => invoke<StartResult>('send', { request, onEvent: channel(onEvent) }),
  run: (request, onEvent) => invoke<StartResult>('run_paths', { request, onEvent: channel(onEvent) }),
  cancel: (runId) => invoke('cancel_run', { runId }),
  history: (key) => invoke('history', { key }),
  bodyUrl: (source) => convertFileSrc(bodyPath(source), BODY_PROTOCOL),
  onWorkspaceEvent: (listener) => listen(WORKSPACE_EVENT, (event) => listener(event.payload as Parameters<typeof listener>[0])),
  onMenu: (listener) => listen<string>(MENU_EVENT, (event) => listener(event.payload)),
};
