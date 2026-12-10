// @vitest-environment jsdom
// jsdom selects Svelte's browser build, the only one that runs the `$effect` reporting unsaved tabs.
import { flushSync } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import { MockIpc } from '../ipc/mock';
import { MOCK_ROOT } from '../ipc/mock-data';
import { AppState } from './app.svelte';

const CATALOG = `${MOCK_ROOT}/catalog.http`;

const settle = (ms = 30): Promise<void> => new Promise((resolve) => setTimeout(resolve, ms));

async function setup(): Promise<{ app: AppState; mock: MockIpc; stop: () => void }> {
  const mock = new MockIpc({ stepDelayMs: 0 });
  const app = new AppState(mock);
  await app.openFolder(MOCK_ROOT);
  const stop = await app.listen();
  return { app, mock, stop };
}

async function makeDirty(app: AppState): Promise<void> {
  await app.tabs.open(CATALOG, false);
  app.tabs.edit(CATALOG, `${app.tabs.get(CATALOG)!.text}\n`);
}

describe('quitting with unsaved edits', () => {
  it('tells the native side whether any tab has unsaved edits', async () => {
    const { app, mock, stop } = await setup();
    await app.tabs.open(CATALOG, false);
    flushSync();
    expect(mock.unsaved).toBe(false);
    await makeDirty(app);
    flushSync();
    expect(mock.unsaved).toBe(true);
    await app.tabs.save();
    flushSync();
    expect(mock.unsaved).toBe(false);
    stop();
  });

  it('quits at once when nothing is unsaved', async () => {
    const { app, mock, stop } = await setup();
    await app.tabs.open(CATALOG, false);
    mock.simulateQuitRequest();
    await settle();
    expect(mock.quits).toBe(1);
    expect(app.toasts.items).toHaveLength(0);
    stop();
  });

  it('asks instead of quitting while a tab is dirty, and dismissing keeps the app open', async () => {
    const { app, mock, stop } = await setup();
    await makeDirty(app);
    mock.simulateQuitRequest();
    await settle();
    expect(mock.quits).toBe(0);
    expect(app.toasts.items).toHaveLength(1);
    app.toasts.dismiss(app.toasts.items[0].id);
    await settle();
    expect(mock.quits).toBe(0);
    expect(app.tabs.get(CATALOG)!.text).not.toBe(app.tabs.get(CATALOG)!.savedText);
    stop();
  });

  it('saves every dirty tab before quitting', async () => {
    const { app, mock, stop } = await setup();
    await makeDirty(app);
    mock.simulateQuitRequest();
    await settle();
    const toast = app.toasts.items[0];
    app.toasts.act(toast.id, toast.actions[0]);
    await settle();
    expect(app.tabs.get(CATALOG)!.text).toBe(app.tabs.get(CATALOG)!.savedText);
    expect(mock.quits).toBe(1);
    stop();
  });

  it('quits without saving when asked to discard', async () => {
    const { app, mock, stop } = await setup();
    await makeDirty(app);
    mock.simulateQuitRequest();
    await settle();
    const toast = app.toasts.items[0];
    app.toasts.act(toast.id, toast.actions[1]);
    await settle();
    expect(mock.quits).toBe(1);
    expect(app.tabs.get(CATALOG)!.text).not.toBe(app.tabs.get(CATALOG)!.savedText);
    stop();
  });

  it('shows one question however often quit is requested', async () => {
    const { app, mock, stop } = await setup();
    await makeDirty(app);
    mock.simulateQuitRequest();
    mock.simulateQuitRequest();
    await settle();
    expect(app.toasts.items).toHaveLength(1);
    stop();
  });

  it('closes an open sheet first, because a modal dialog makes the toast unreachable', async () => {
    const { app, mock, stop } = await setup();
    await makeDirty(app);
    app.importOpen = true;
    app.settings.open = true;
    app.palette.open = true;
    mock.simulateQuitRequest();
    await settle();
    expect([app.importOpen, app.settings.open, app.palette.open]).toEqual([false, false, false]);
    expect(app.toasts.items).toHaveLength(1);
    stop();
  });

  it('stays open and names the failure when a save fails', async () => {
    const { app, mock, stop } = await setup();
    await makeDirty(app);
    vi.spyOn(mock, 'saveFile').mockRejectedValue({ kind: 'usage.unwritable_file', message: 'read-only volume' });
    mock.simulateQuitRequest();
    await settle();
    const toast = app.toasts.items[0];
    app.toasts.act(toast.id, toast.actions[0]);
    await settle();
    expect(mock.quits).toBe(0);
    expect(app.toasts.items.map((item) => item.message)).toContain('read-only volume');
    stop();
  });
});
