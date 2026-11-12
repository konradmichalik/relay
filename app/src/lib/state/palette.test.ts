// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { dispatch } from '../commands';
import { MOCK_ROOT } from '../ipc/mock-data';
import { AppState } from './app.svelte';
import { fakeIpc } from './fakeIpc';

const SHELVES = `${MOCK_ROOT}/shelves/shelves.http`;

async function setup() {
  const fake = fakeIpc();
  const app = new AppState(fake.ipc);
  const unregister = app.registerCommands();
  await app.openFolder(MOCK_ROOT);
  return { app, unregister, ...fake };
}

afterEach(() => localStorage.clear());

describe('command palette', () => {
  it('opens with ⌘K and loads the outlines of files that were never opened and the variables', async () => {
    const { app, unregister } = await setup();
    app.workspace.selectEnvironment('local');
    dispatch('view.jumpTo');
    expect(app.palette.open).toBe(true);
    await app.palette.load();
    const files = app.workspace.workspace?.files ?? [];
    expect(files.every((file) => app.workspace.outlines[file.path])).toBe(true);
    expect(app.palette.variables.map((info) => [info.name, info.value])).toEqual([
      ['host', '***'],
      ['password', '***'],
    ]);
    unregister();
  });

  it('opens a chosen request in the editor and closes', async () => {
    const { app, unregister } = await setup();
    app.palette.show();
    await app.palette.load();
    const request = app.workspace.outlines[SHELVES].requests[0];
    await app.choosePaletteItem({
      kind: 'request',
      id: 'x',
      label: '',
      fields: [],
      path: SHELVES,
      index: request.index,
      method: request.method,
      detail: '',
    });
    expect(app.palette.open).toBe(false);
    expect(app.tabs.activePath).toBe(SHELVES);
    expect(app.tabs.reveal).toMatchObject({ path: SHELVES, index: request.index });
    unregister();
  });

  it('dispatches a chosen command', async () => {
    const { app, unregister } = await setup();
    app.palette.show();
    const before = app.environmentRequest;
    await app.choosePaletteItem({ kind: 'command', id: 'x', label: '', fields: [], command: 'run.switchEnvironment', shortcut: null });
    expect(app.environmentRequest).toBe(before + 1);
    expect(app.palette.open).toBe(false);
    unregister();
  });

  it('runs the open file in the runner when "Test file" is chosen', async () => {
    const { app, unregister } = await setup();
    await app.tabs.open(`${MOCK_ROOT}/catalog.http`, false);
    app.palette.show();
    await app.choosePaletteItem({ kind: 'command', id: 'x', label: '', fields: [], command: 'run.testFile', shortcut: null });
    await vi.waitFor(() => expect(app.runs.runner.open).toBe(true));
    unregister();
  });

  it('copies the reference of a chosen variable, never its value', async () => {
    const { app, unregister } = await setup();
    const writeText = vi.fn(async () => {});
    Object.defineProperty(navigator, 'clipboard', { value: { writeText }, configurable: true });
    await app.choosePaletteItem({ kind: 'variable', id: 'x', label: 'password', fields: [], value: '***', masked: true, detail: '' });
    expect(writeText).toHaveBeenCalledWith('{{password}}');
    expect(app.toasts.items.at(-1)?.title).toContain('{{password}}');
    unregister();
  });
});
