// Native menu commands (M4-01) and the window start: each id reaches the store it names.
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { dispatch } from '../commands';
import { MockIpc } from '../ipc/mock';
import { MOCK_ROOT } from '../ipc/mock-data';
import { AppState } from './app.svelte';
import { startFolder } from './launch';

const CATALOG = `${MOCK_ROOT}/catalog.http`;
const settle = (ms = 30): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));

function memoryStorage(): Storage {
  const items = new Map<string, string>();
  return {
    get length() {
      return items.size;
    },
    clear: () => items.clear(),
    getItem: (key) => items.get(key) ?? null,
    key: (index) => [...items.keys()][index] ?? null,
    removeItem: (key) => void items.delete(key),
    setItem: (key, value) => void items.set(key, String(value)),
  };
}

beforeEach(() => {
  vi.stubGlobal('localStorage', memoryStorage());
  vi.stubGlobal('sessionStorage', memoryStorage());
});

afterEach(() => {
  vi.unstubAllGlobals();
});

async function setup(): Promise<{ app: AppState; mock: MockIpc; reload: ReturnType<typeof vi.fn>; stop: () => void }> {
  const mock = new MockIpc({ stepDelayMs: 0 });
  const reload = vi.fn();
  const app = new AppState(mock, reload);
  const stop = app.registerCommands();
  await app.openFolder(MOCK_ROOT);
  return { app, mock, reload, stop };
}

async function sendListBooks(app: AppState, times: number): Promise<void> {
  await app.tabs.open(CATALOG, false);
  const index = app.tabs.get(CATALOG)!.outline!.requests.find((r) => r.name === 'List books')!.index;
  for (let n = 0; n < times; n++) {
    await app.runs.send(index);
    // Two sends of one request within 150 ms count as one (docs/implementation.md §13).
    await settle(170);
  }
}

describe('menu commands', () => {
  it('opens Settings › About from the About item', async () => {
    const { app, stop } = await setup();
    dispatch('app.about');
    expect(app.settings.open).toBe(true);
    expect(app.settings.section).toBe('about');
    stop();
  });

  it('opens the import sheet only with a folder', async () => {
    const mock = new MockIpc({ stepDelayMs: 0 });
    const app = new AppState(mock, vi.fn());
    const stop = app.registerCommands();
    dispatch('file.import');
    expect(app.importOpen).toBe(false);
    expect(app.toasts.items.map((toast) => toast.title)).toEqual(['Open a folder first.']);
    await app.openFolder(MOCK_ROOT);
    dispatch('file.import');
    expect(app.importOpen).toBe(true);
    stop();
  });

  it('steps through the history like [ and ]', async () => {
    const { app, stop } = await setup();
    app.workspace.selectEnvironment('local');
    await sendListBooks(app, 3);
    expect(app.tabs.get(CATALOG)!.history!.entries).toHaveLength(3);
    dispatch('view.historyPrevious');
    expect(app.tabs.get(CATALOG)!.position).toBe(2);
    dispatch('view.historyPrevious');
    dispatch('view.historyPrevious');
    expect(app.tabs.get(CATALOG)!.position).toBe(1);
    dispatch('view.historyNext');
    dispatch('view.historyNext');
    expect(app.tabs.get(CATALOG)!.position).toBeNull();
    stop();
  });

  it('cancels the send of the active tab and the running file run', async () => {
    const { app, mock, stop } = await setup();
    const cancel = vi.spyOn(mock, 'cancel');
    await app.tabs.open(CATALOG, false);
    app.tabs.update(CATALOG, { runId: 'send-1' });
    dispatch('run.cancel');
    await settle(0);
    expect(cancel).toHaveBeenLastCalledWith('send-1');
    app.runs.runner.testing = true;
    app.runs.runner.run = { runId: 'run-7' } as typeof app.runs.runner.run;
    dispatch('run.cancel');
    await settle(0);
    expect(cancel).toHaveBeenLastCalledWith('run-7');
    stop();
  });

  it('clears the recent folders and mirrors them into the menu', async () => {
    const { app, mock, stop } = await setup();
    await settle(0);
    expect(mock.recentMenu.map((folder) => folder.root)).toEqual([MOCK_ROOT]);
    dispatch('file.clearRecent');
    await settle(0);
    expect(app.workspace.recent).toEqual([]);
    expect(mock.recentMenu).toEqual([]);
    expect(localStorage.getItem('relay.recent')).toBe('[]');
    stop();
  });

  it('opens the help pages by name', async () => {
    const { mock, stop } = await setup();
    const openLink = vi.spyOn(mock, 'openLink').mockResolvedValue();
    dispatch('help.docs');
    dispatch('help.changelog');
    dispatch('help.issues');
    await settle(0);
    expect(openLink.mock.calls.map(([link]) => link)).toEqual(['docs', 'changelog', 'issues']);
    stop();
  });

  it('reports a help page that cannot open', async () => {
    const { app, mock, stop } = await setup();
    vi.spyOn(mock, 'openLink').mockRejectedValue({ kind: 'app.open_link', message: 'no browser' });
    dispatch('help.docs');
    await settle(0);
    expect(app.toasts.items.at(-1)?.message).toBe('no browser');
    stop();
  });
});

describe('menu commands behind a sheet', () => {
  it('ignores the accelerators while the settings sheet is open, except its own', async () => {
    const { app, stop } = await setup();
    await app.tabs.open(CATALOG, false);
    await app.settings.show('general');
    dispatch('file.closeTab');
    dispatch('view.toggleSidebar');
    expect(app.tabs.tabs).toHaveLength(1);
    expect(app.layout.prefs.sidebarVisible).toBe(true);
    dispatch('app.about');
    expect(app.settings.section).toBe('about');
    stop();
  });

  it('ignores the accelerators while the palette or the import sheet is open', async () => {
    const { app, stop } = await setup();
    await app.tabs.open(CATALOG, false);
    app.palette.show();
    dispatch('file.closeTab');
    dispatch('app.settings');
    expect(app.tabs.tabs).toHaveLength(1);
    expect(app.settings.open).toBe(false);
    app.palette.close();
    dispatch('file.import');
    dispatch('file.closeTab');
    dispatch('view.jumpTo');
    expect(app.tabs.tabs).toHaveLength(1);
    expect(app.palette.open).toBe(false);
    app.importOpen = false;
    dispatch('file.closeTab');
    expect(app.tabs.tabs).toHaveLength(0);
    stop();
  });
});

describe('settings actions', () => {
  it('switches the language: menu first, then the webview, then a reload that keeps the folder', async () => {
    const { app, mock, reload } = await setup();
    const save = vi.spyOn(mock, 'saveAppSettings');
    await app.settings.setLanguage('de');
    expect(save).toHaveBeenCalledWith({ language: 'de', checkForUpdates: false });
    expect(localStorage.getItem('relay.language')).toBe('"de"');
    expect(sessionStorage.getItem('relay.reloadRoot')).toBe(MOCK_ROOT);
    expect(reload).toHaveBeenCalledOnce();
  });

  it('refuses a language switch that would lose unsaved edits', async () => {
    const { app, mock, reload } = await setup();
    const save = vi.spyOn(mock, 'saveAppSettings');
    await app.tabs.open(CATALOG, false);
    app.tabs.edit(CATALOG, `${app.tabs.get(CATALOG)!.text}\n`);
    expect(app.settings.languageLocked).toBe(true);
    await app.settings.setLanguage('de');
    expect(save).not.toHaveBeenCalled();
    expect(reload).not.toHaveBeenCalled();
  });

  it('clears the stored history and empties the open tabs', async () => {
    const { app, mock } = await setup();
    app.workspace.selectEnvironment('local');
    await sendListBooks(app, 2);
    app.tabs.update(CATALOG, { position: 1 });
    expect(await app.settings.clearHistory()).toBe(true);
    expect(app.tabs.get(CATALOG)!.history!.entries).toEqual([]);
    expect(app.tabs.get(CATALOG)!.position).toBeNull();
    const key = app.tabs.get(CATALOG)!.history!.key;
    expect((await mock.history(key)).entries).toEqual([]);
  });
});

describe('window start', () => {
  it('picks the reload folder, then the launch setting', () => {
    const recent = [{ root: '/a', name: 'a' }];
    expect(startFolder('/r', 'welcome', recent)).toBe('/r');
    expect(startFolder(null, 'reopen', recent)).toBe('/a');
    expect(startFolder(null, 'welcome', recent)).toBeNull();
    expect(startFolder(null, 'reopen', [])).toBeNull();
  });

  it('reopens the last folder when asked to and pushes the language to the menu', async () => {
    localStorage.setItem('relay.launch', '"reopen"');
    localStorage.setItem('relay.recent', JSON.stringify([{ root: MOCK_ROOT, name: 'bookshelf' }]));
    localStorage.setItem('relay.language', '"de"');
    const mock = new MockIpc({ stepDelayMs: 0 });
    const app = new AppState(mock, vi.fn());
    await app.listen();
    await app.start();
    await settle(0);
    expect(app.workspace.workspace?.root).toBe(MOCK_ROOT);
    expect(await mock.appSettings()).toEqual({ language: 'de', checkForUpdates: false });
  });

  it('shows the start window by default', async () => {
    localStorage.setItem('relay.recent', JSON.stringify([{ root: MOCK_ROOT, name: 'bookshelf' }]));
    const app = new AppState(new MockIpc({ stepDelayMs: 0 }), vi.fn());
    await app.listen();
    await app.start();
    expect(app.workspace.workspace).toBeNull();
  });

  it('lets a relay open request win over the launch setting', async () => {
    localStorage.setItem('relay.launch', '"reopen"');
    localStorage.setItem('relay.recent', JSON.stringify([{ root: '/elsewhere', name: 'elsewhere' }]));
    const mock = new MockIpc({ stepDelayMs: 0 });
    const app = new AppState(mock, vi.fn());
    const open = vi.spyOn(mock, 'openWorkspace');
    await app.listen();
    mock.simulateOpenRequest(MOCK_ROOT);
    await app.start();
    await settle();
    expect(open.mock.calls.map(([root]) => root)).toEqual([MOCK_ROOT]);
  });
});
