// `Ipc` over Tauri: one `invoke` per command (`src-tauri/src/commands/`), run events through a
// `Channel`, workspace and menu events through `listen`. Contract and errors in docs/ipc.md.
import { Channel, convertFileSrc, invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { Ipc, RunEvent, StartResult } from './contract';

/** Emitted by the workspace watcher; kept in sync with `WORKSPACE_EVENT` in `src-tauri/src/commands/workspace.rs`. */
export const WORKSPACE_EVENT = 'workspace-event';
/** Emitted by native menu items; kept in sync with `MENU_EVENT` in `src-tauri/src/menu.rs`. */
export const MENU_EVENT = 'menu';
/** Emitted by the launch handoff (`relay open`, `relay://open`) with the absolute path to open. */
export const OPEN_REQUEST_EVENT = 'open-request';
/** Emitted when a quit or window close waits for the view; `QUIT_REQUEST_EVENT` in `src-tauri/src/quit.rs`. */
export const QUIT_REQUEST_EVENT = 'quit-request';
/** Emitted after the specs of the workspace were read again; `SPEC_EVENT` in `src-tauri/src/commands/spec.rs`. */
export const SPEC_EVENT = 'spec-event';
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
  referencedFile: (path, reference) => invoke('referenced_file', { path, reference }),
  saveFile: (path, text, baseHash) => invoke('save_file', { path, text, baseHash }),
  outline: (path, text) => invoke('outline', { path, text }),
  externalChange: (baseHash, dirty, path) => invoke('external_change', { baseHash, dirty, path }),
  send: (request, onEvent) => invoke<StartResult>('send', { request, onEvent: channel(onEvent) }),
  run: (request, onEvent) => invoke<StartResult>('run_paths', { request, onEvent: channel(onEvent) }),
  cancel: (runId) => invoke('cancel_run', { runId }),
  history: (key) => invoke('history', { key }),
  diffHistory: (key, currentId, baseId) => invoke('diff_history', { key, currentId, baseId }),
  bodyUrl: (source) => convertFileSrc(bodyPath(source), BODY_PROTOCOL),
  onWorkspaceEvent: (listener) => listen(WORKSPACE_EVENT, (event) => listener(event.payload as Parameters<typeof listener>[0])),
  onMenu: (listener) => listen<string>(MENU_EVENT, (event) => listener(event.payload)),
  explainVariable: (query) => invoke('explain_variable', { query }),
  listVariables: (query) => invoke('list_variables', { query }),
  variableOverview: (query) => invoke('variable_overview', { query }),
  revealVariable: (query) => invoke('reveal_variable', { query }),
  clearGlobals: () => invoke('clear_globals'),
  trustNeeds: () => invoke('trust_needs'),
  setTrust: (trusted) => invoke('set_trust', { trusted }),
  workspaceSettings: () => invoke('workspace_settings'),
  saveWorkspaceSettings: (settings) => invoke('save_workspace_settings', { settings }),
  clearHistory: () => invoke('clear_history'),
  appSettings: () => invoke('app_settings'),
  saveAppSettings: (settings) => invoke('save_app_settings', { settings }),
  networkSettings: () => invoke('network_settings'),
  saveNetworkSettings: (settings) => invoke('save_network_settings', { settings }),
  appInfo: () => invoke('app_info'),
  updateStatus: () => invoke('update_status'),
  checkForUpdates: (manual) => invoke('check_for_updates', { manual }),
  openLink: (link) => invoke('open_link', { link }),
  setRecentFolders: (folders) => invoke('set_recent_folders', { folders }),
  importCurl: (command) => invoke('import_curl', { command }),
  insertSchemaCheck: (request) => invoke('insert_schema_check', { request }),
  requestForm: (path, text, index) => invoke('request_form', { path, text, index }),
  editRequest: (query) => invoke('edit_request', { query }),
  createFile: (relativePath) => invoke('create_file', { relativePath }),
  savePrivateVariable: (variable) => invoke('save_private_variable', { variable }),
  exampleWorkspace: () => invoke('example_workspace'),
  saveBody: (source, suggestedName) => invoke('save_body', { source, suggestedName }),
  runCommand: (request) => invoke('run_command', { request }),
  exportJunit: (runId) => invoke('export_junit', { runId }),
  onOpenRequest: async (listener) => {
    const unlisten = await listen<string>(OPEN_REQUEST_EVENT, (event) => listener(event.payload));
    // A cold start's path arrives before the webview listens; the app keeps it until taken.
    const pending = await invoke<string | null>('take_open_request');
    if (pending !== null) listener(pending);
    return unlisten;
  },
  setUnsaved: (unsaved) => invoke('set_unsaved', { unsaved }),
  quitApp: () => invoke('quit_app'),
  onQuitRequest: (listener) => listen(QUIT_REQUEST_EVENT, () => listener()),
  cliStatus: () => invoke('cli_status'),
  installCli: () => invoke('install_cli'),
  uninstallCli: () => invoke('uninstall_cli'),
  localIjhttp: () => invoke('local_ijhttp'),
  specs: () => invoke('specs'),
  matchRequests: (query) => invoke('match_requests', { query }),
  specCoverage: (query) => invoke('spec_coverage', { query }),
  chooseOperation: (choice) => invoke('choose_operation', { choice }),
  operationDocs: (operation) => invoke('operation_docs', { operation }),
  addRemoteSpec: (url) => invoke('add_remote_spec', { url }),
  reloadRemoteSpec: (url) => invoke('reload_remote_spec', { url }),
  removeRemoteSpec: (url) => invoke('remove_remote_spec', { url }),
  askServer: (query) => invoke('ask_server', { query }),
  onSpecEvent: (listener) => listen(SPEC_EVENT, (event) => listener(event.payload as Parameters<typeof listener>[0])),
};
