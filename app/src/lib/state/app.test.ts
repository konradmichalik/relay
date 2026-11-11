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
