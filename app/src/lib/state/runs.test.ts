import { describe, expect, it, vi } from 'vitest';
import { MockIpc } from '../ipc/mock';
import { MOCK_ROOT } from '../ipc/mock-data';
import { AppState } from './app.svelte';
import { OUTLINE_DEBOUNCE_MS } from './tabs.svelte';

const CATALOG = `${MOCK_ROOT}/catalog.http`;

const settle = (ms = 30): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));

async function setup(): Promise<{ app: AppState; mock: MockIpc }> {
  const mock = new MockIpc({ stepDelayMs: 0 });
  const app = new AppState(mock);
  await app.openFolder(MOCK_ROOT);
  await app.tabs.open(CATALOG, false);
  return { app, mock };
}

async function editCatalog(app: AppState, text: string): Promise<void> {
  app.tabs.edit(CATALOG, text);
  await settle(OUTLINE_DEBOUNCE_MS + 30);
}

function indexOf(app: AppState, name: string): number {
  const request = app.tabs.get(CATALOG)?.outline?.requests.find((r) => r.name === name);
  if (!request) throw new Error(`no request ${name}`);
  return request.index;
}

describe('send of a block with a syntax error', () => {
  it('sends nothing for the incomplete block, the complete one still sends', async () => {
    const { app, mock } = await setup();
    app.workspace.selectEnvironment('local');
    await editCatalog(app, '### Broken\nGET {{host}}/a\nAccept json\n\n### Fine\nGET {{host}}/b\n');
    const send = vi.spyOn(mock, 'send');
    await app.runs.send(indexOf(app, 'Broken'));
    expect(send).not.toHaveBeenCalled();
    expect(app.tabs.get(CATALOG)?.response.kind).toBe('idle');
    await app.runs.send(indexOf(app, 'Fine'));
    expect(send).toHaveBeenCalledTimes(1);
  });
});

describe('missing variables', () => {
  it('re-sends the refused request once with the entered values', async () => {
    const { app, mock } = await setup();
    await app.runs.send(indexOf(app, 'List books'));
    const refused = app.tabs.get(CATALOG)?.response;
    expect(refused?.kind === 'refused' && refused.error.missingVariables).toEqual(['host']);
    const send = vi.spyOn(mock, 'send');
    await app.runs.sendOnce(CATALOG, { host: 'http://127.0.0.1:8787' });
    expect(send).toHaveBeenCalledWith(
      expect.objectContaining({ index: indexOf(app, 'List books'), onceValues: { host: 'http://127.0.0.1:8787' } }),
      expect.any(Function),
    );
    await settle();
    expect(app.tabs.get(CATALOG)?.response.kind).toBe('done');
  });

  it('does not keep once values for later sends', async () => {
    const { app, mock } = await setup();
    await app.runs.send(indexOf(app, 'List books'));
    await app.runs.sendOnce(CATALOG, { host: 'http://127.0.0.1:8787' });
    await settle();
    const send = vi.spyOn(mock, 'send');
    await settle(200);
    await app.runs.send(indexOf(app, 'List books'));
    expect(send.mock.calls[0][0].onceValues).toBeUndefined();
    expect(app.tabs.get(CATALOG)?.response.kind).toBe('refused');
  });

  it('saves the values to the private env file of the environment, then re-sends', async () => {
    const { app, mock } = await setup();
    app.workspace.selectEnvironment('local');
    await editCatalog(app, '### Keyed\nGET {{host}}/catalog?key={{apiKey}}\n');
    await app.runs.send(indexOf(app, 'Keyed'));
    const save = vi.spyOn(mock, 'savePrivateVariable');
    const send = vi.spyOn(mock, 'send');
    await app.runs.savePrivate(CATALOG, { apiKey: 'k-1' });
    expect(save).toHaveBeenCalledWith({ path: CATALOG, environment: 'local', name: 'apiKey', value: 'k-1' });
    expect(send).toHaveBeenCalledTimes(1);
    expect(send.mock.calls[0][0].onceValues).toBeUndefined();
    expect(app.toasts.items.map((toast) => toast.title)).toContain('Saved to http-client.private.env.json');
    await settle();
    expect(app.tabs.get(CATALOG)?.response.kind).toBe('done');
  });

  it('reports a failed save as a toast and sends nothing', async () => {
    const { app, mock } = await setup();
    app.workspace.selectEnvironment('local');
    await editCatalog(app, '### Keyed\nGET {{host}}/catalog?key={{apiKey}}\n');
    await app.runs.send(indexOf(app, 'Keyed'));
    vi.spyOn(mock, 'savePrivateVariable').mockRejectedValue({ kind: 'io.denied', message: 'permission denied' });
    const send = vi.spyOn(mock, 'send');
    await app.runs.savePrivate(CATALOG, { apiKey: 'k-1' });
    expect(send).not.toHaveBeenCalled();
    expect(app.toasts.items.map((toast) => toast.message)).toContain('permission denied');
  });
});

describe('open example', () => {
  it('opens the folder the backend returns', async () => {
    const mock = new MockIpc({ stepDelayMs: 0 });
    const app = new AppState(mock);
    const example = vi.spyOn(mock, 'exampleWorkspace');
    await app.openExample();
    expect(example).toHaveBeenCalled();
    expect(app.workspace.workspace?.root).toBe(MOCK_ROOT);
  });
});
