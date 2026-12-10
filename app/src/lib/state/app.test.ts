import { describe, expect, it, vi } from 'vitest';
import { MockIpc } from '../ipc/mock';
import { MOCK_ROOT } from '../ipc/mock-data';
import { AppState } from './app.svelte';
import { OUTLINE_DEBOUNCE_MS } from './tabs.svelte';

const CATALOG = `${MOCK_ROOT}/catalog.http`;
const AUTH = `${MOCK_ROOT}/auth.http`;
const SHELVES = `${MOCK_ROOT}/shelves/shelves.http`;

async function setup(): Promise<{ app: AppState; mock: MockIpc }> {
  const mock = new MockIpc({ stepDelayMs: 0 });
  const app = new AppState(mock);
  await app.openFolder(MOCK_ROOT);
  return { app, mock };
}

const settle = (ms = 30): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));

function indexOf(app: AppState, path: string, name: string): number {
  const request = app.tabs.get(path)?.outline?.requests.find((r) => r.name === name);
  if (!request) throw new Error(`no request ${name}`);
  return request.index;
}

describe('tabs with buffers', () => {
  it('opens a preview tab that the next single click replaces', async () => {
    const { app } = await setup();
    await app.tabs.open(CATALOG, true);
    await app.tabs.open(AUTH, true);
    expect(app.tabs.tabs.map((t) => [t.path, t.preview])).toEqual([[AUTH, true]]);
    app.tabs.edit(AUTH, `${app.tabs.get(AUTH)!.text}\n`);
    await app.tabs.open(CATALOG, true);
    expect(app.tabs.tabs.map((t) => [t.path, t.preview])).toEqual([[AUTH, false], [CATALOG, true]]);
  });

  it('refreshes the outline after edits and reopens closed tabs', async () => {
    const { app } = await setup();
    await app.tabs.open(CATALOG, false);
    const before = app.tabs.get(CATALOG)!.outline!.requests.length;
    app.tabs.edit(CATALOG, `${app.tabs.get(CATALOG)!.text}\n### Extra\nGET {{host}}/extra\n`);
    await settle(OUTLINE_DEBOUNCE_MS + 30);
    expect(app.tabs.get(CATALOG)!.outline!.requests.length).toBe(before + 1);
    await app.tabs.save();
    app.tabs.close();
    expect(app.tabs.tabs).toHaveLength(0);
    await app.tabs.reopen();
    expect(app.tabs.activePath).toBe(CATALOG);
  });
});

describe('external changes', () => {
  it('reloads a clean buffer silently', async () => {
    const { app, mock } = await setup();
    const stop = await app.listen();
    await app.tabs.open(CATALOG, false);
    mock.simulateExternalWrite(CATALOG, 'GET https://example.test/\n');
    await settle();
    expect(app.tabs.get(CATALOG)!.text).toBe('GET https://example.test/\n');
    expect(app.toasts.items).toHaveLength(0);
    stop();
  });

  it('keeps a dirty buffer and asks with a toast', async () => {
    const { app, mock } = await setup();
    const stop = await app.listen();
    await app.tabs.open(CATALOG, false);
    app.tabs.edit(CATALOG, 'mine');
    mock.simulateExternalWrite(CATALOG, 'theirs');
    await settle();
    expect(app.tabs.get(CATALOG)!.text).toBe('mine');
    const toast = app.toasts.items[0];
    expect(toast.actions.map((a) => a.label)).toEqual(['Use disk version', 'Keep mine']);
    app.toasts.act(toast.id, toast.actions[0]);
    expect(app.tabs.get(CATALOG)!.text).toBe('theirs');
    stop();
  });
});

describe('send and production guard', () => {
  it('drives the response state and the file glyph from events', async () => {
    const { app } = await setup();
    app.workspace.selectEnvironment('local');
    await app.tabs.open(CATALOG, false);
    await app.runs.send(indexOf(app, CATALOG, 'List books'));
    await settle();
    const response = app.tabs.get(CATALOG)!.response;
    expect(response.kind).toBe('done');
    expect(response.kind === 'done' && response.response?.status).toBe(200);
    expect(app.workspace.glyph(app.workspace.fileByPath(CATALOG)!)).toBe('passed');
    expect(app.tabs.get(CATALOG)!.history?.entries.length).toBeGreaterThan(0);
  });

  it('asks before a writing request in production and sends only when confirmed', async () => {
    const { app, mock } = await setup();
    const send = vi.spyOn(mock, 'send');
    app.workspace.selectEnvironment('production');
    await app.tabs.open(SHELVES, false);
    await app.runs.send(indexOf(app, SHELVES, 'Create a shelf'));
    expect(app.runs.confirmation?.kind).toBe('send');
    expect(send).not.toHaveBeenCalled();
    await app.runs.send(indexOf(app, SHELVES, 'Create a shelf'));
    expect(send).not.toHaveBeenCalled();
    app.runs.confirm();
    await settle();
    expect(send).toHaveBeenCalledWith(expect.objectContaining({ confirmedProduction: true }), expect.any(Function));
    expect(app.runs.confirmation).toBeNull();
  });

  it('turns the backend refusal of a file run into the same confirmation', async () => {
    const { app } = await setup();
    app.workspace.selectEnvironment('production');
    await app.tabs.open(SHELVES, false);
    await app.runs.testFile();
    expect(app.runs.confirmation).toEqual({ kind: 'run', environment: 'production', paths: [SHELVES], methods: ['POST'] });
    app.runs.dismissConfirmation();
    expect(app.runs.confirmation).toBeNull();
  });
});

describe('copyText', () => {
  it('copies and says what was copied, or says that it could not', async () => {
    const { app } = await setup();
    const write = vi.fn().mockResolvedValueOnce(undefined).mockRejectedValueOnce(new Error('denied'));
    vi.stubGlobal('navigator', { clipboard: { writeText: write } });

    await app.copyText('tests/http/general.http');
    await app.copyText('{{host}}');

    expect(write).toHaveBeenNthCalledWith(1, 'tests/http/general.http');
    expect(app.toasts.items.map((toast) => [toast.tone, toast.title])).toEqual([
      ['info', 'Copied tests/http/general.http'],
      ['warn', 'Could not copy to the clipboard'],
    ]);
    vi.unstubAllGlobals();
  });
});

describe('sendRequestAt', () => {
  it('sends the request of the menu only while its file is still the active one', async () => {
    const { app } = await setup();
    const send = vi.spyOn(app.runs, 'send').mockResolvedValue();

    await app.sendRequestAt(AUTH, 2);
    expect(send).toHaveBeenCalledWith(2);

    // The user switches to another file while the request is being opened: that one is not sent.
    send.mockClear();
    vi.spyOn(app.runs, 'activeRequestChanged').mockImplementationOnce(async () => {
      await app.tabs.open(CATALOG, false);
    });
    await app.sendRequestAt(AUTH, 2);
    expect(send).not.toHaveBeenCalled();
  });
});

describe('a rescan of the workspace', () => {
  it('checks every open buffer for a change on disk, since the watcher missed what happened before it was ready', async () => {
    const { app } = await setup();
    await app.tabs.open(AUTH, false);
    await app.tabs.open(CATALOG, false);
    const check = vi.spyOn(app.tabs, 'externalChange').mockResolvedValue();

    await app.handleWorkspaceEvent({ type: 'rescan' });

    expect(check.mock.calls.map(([path]) => path).sort()).toEqual([AUTH, CATALOG].sort());
  });
});

describe('a referenced handler or body file', () => {
  it('is shown with its path below the folder, at the line a script error names', async () => {
    const { app, mock } = await setup();
    const read = vi.spyOn(mock, 'referencedFile');

    await app.showReferencedFile(CATALOG, 'checks/list.js');
    expect(app.peeked).toMatchObject({ name: 'checks/list.js', truncated: false, line: null });
    expect(app.peeked!.text).toContain('client.test');

    await app.showErrorLocation(SHELVES, 'checks/list.js', 2);
    expect(read).toHaveBeenLastCalledWith(SHELVES, `${MOCK_ROOT}/checks/list.js`);
    expect(app.peeked).toMatchObject({ name: 'checks/list.js', line: 2 });
  });

  it('says why in a toast when it cannot be read, and shows nothing', async () => {
    const { app } = await setup();

    await app.showReferencedFile(CATALOG, 'checks/gone.txt');

    expect(app.peeked).toBeNull();
    expect(app.toasts.items.map((toast) => toast.message)).toEqual(['checks/gone.txt does not exist']);
  });
});

describe('opening another folder', () => {
  async function dirty(): Promise<{ app: AppState; mock: MockIpc; edited: string }> {
    const { app, mock } = await setup();
    await app.tabs.open(CATALOG, false);
    const edited = `${app.tabs.get(CATALOG)!.text}\n### Extra\nGET {{host}}/extra\n`;
    app.tabs.edit(CATALOG, edited);
    return { app, mock, edited };
  }

  it('asks before it closes tabs with unsaved edits, also for a relay:// open request', async () => {
    const { app, mock, edited } = await dirty();
    const stop = await app.listen();
    const open = vi.spyOn(mock, 'openWorkspace');

    mock.simulateOpenRequest('/elsewhere');
    await settle();

    expect(open).not.toHaveBeenCalled();
    expect(app.tabs.get(CATALOG)!.text).toBe(edited);
    expect(app.toasts.items.map((toast) => toast.actions.length)).toEqual([2]);
    stop();
  });

  it('saves every edit before it opens the folder, or discards them when told to', async () => {
    const saved = await dirty();
    const save = vi.spyOn(saved.mock, 'saveFile');
    await saved.app.openFolder(MOCK_ROOT);
    saved.app.toasts.act(saved.app.toasts.items[0].id, saved.app.toasts.items[0].actions[0]);
    await settle();
    expect(save).toHaveBeenCalledWith(CATALOG, saved.edited, expect.any(String));
    expect(saved.app.tabs.tabs).toHaveLength(0);

    const discarded = await dirty();
    const untouched = vi.spyOn(discarded.mock, 'saveFile');
    await discarded.app.openFolder(MOCK_ROOT);
    discarded.app.toasts.act(discarded.app.toasts.items[0].id, discarded.app.toasts.items[0].actions[1]);
    await settle();
    expect(untouched).not.toHaveBeenCalled();
    expect(discarded.app.tabs.tabs).toHaveLength(0);
  });
});
