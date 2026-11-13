import { listen, type UnlistenFn } from '@tauri-apps/api/event';

// Ids of the custom native menu items, kept in sync with `src-tauri/src/menu.rs`.
export const COMMAND_IDS = [
  'app.about',
  'app.settings',
  'file.openFolder',
  'file.clearRecent',
  'file.import',
  'file.newRequest',
  'file.save',
  'file.closeTab',
  'file.reopenClosedTab',
  'edit.findInResponse',
  'view.toggleSidebar',
  'view.toggleResponse',
  'view.jumpTo',
  'view.allTabs',
  'view.variables',
  'view.toggleForm',
  'view.historyPrevious',
  'view.historyNext',
  'run.send',
  'run.testFile',
  'run.cancel',
  'run.runAgain',
  'run.rerunFailed',
  'run.exportJunit',
  'run.showLastRun',
  'run.backToResponse',
  'run.switchEnvironment',
  'help.docs',
  'help.changelog',
  'help.issues',
] as const;

export type CommandId = (typeof COMMAND_IDS)[number];
type Handler = () => void;

const handlers = new Map<CommandId, Handler>();
let allows: (id: CommandId) => boolean = () => true;

export function isCommandId(value: unknown): value is CommandId {
  return typeof value === 'string' && (COMMAND_IDS as readonly string[]).includes(value);
}

export function registerCommand(id: CommandId, handler: Handler): () => void {
  handlers.set(id, handler);
  return () => handlers.delete(id);
}

/** The palette lists only commands that do something in this window. */
export function hasHandler(id: CommandId): boolean {
  return handlers.has(id);
}

/**
 * Native menu accelerators never reach the webview's key handling, so a modal sheet cannot stop
 * them there; this check does. Returns a function that lifts it again.
 */
export function setCommandGate(gate: (id: CommandId) => boolean): () => void {
  allows = gate;
  return () => {
    allows = () => true;
  };
}

export function dispatch(id: CommandId): void {
  if (!allows(id)) {
    return;
  }
  const handler = handlers.get(id);
  if (handler) {
    handler();
    return;
  }
  // Views register their commands in later issues; until then this shows the menu reaches the UI.
  console.warn(`relay: no handler for command "${id}"`);
}

// Native menu items emit `menu` with their id as payload (see `src-tauri/src/main.rs`).
export function listenToMenu(): Promise<UnlistenFn> {
  return listen<string>('menu', (event) => {
    if (isCommandId(event.payload)) {
      dispatch(event.payload);
    }
  });
}
