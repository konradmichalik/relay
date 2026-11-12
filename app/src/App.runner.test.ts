// @vitest-environment jsdom
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { MockIpc } from './lib/ipc/mock';
import { MOCK_ROOT } from './lib/ipc/mock-data';

const mock = vi.hoisted(() => ({ ipc: null as unknown as MockIpc }));

vi.mock('./lib/ipc', async () => {
  const { MockIpc: Mock } = await import('./lib/ipc/mock');
  mock.ipc = new Mock({ stepDelayMs: 0 });
  return { ipc: mock.ipc, inTauri: () => false };
});

const { default: App } = await import('./App.svelte');

globalThis.ResizeObserver ??= class {
  observe(): void {}
  unobserve(): void {}
  disconnect(): void {}
};

beforeEach(() => {
  Object.defineProperty(window, 'innerWidth', { configurable: true, value: 1440 });
});

afterEach(() => {
  localStorage.clear();
  vi.restoreAllMocks();
});

async function openWorkspace(): Promise<void> {
  render(App);
  await fireEvent.click(screen.getByRole('button', { name: /Open folder/ }));
  await waitFor(() => expect(screen.getByRole('button', { name: /^catalog\.http/ })).toBeTruthy());
}

async function openCatalog(): Promise<void> {
  await fireEvent.click(screen.getByRole('button', { name: /^catalog\.http/ }));
  await waitFor(() => expect(screen.getByRole('button', { name: /Test file/ })).toBeTruthy());
}

const runner = (): HTMLElement | null => screen.queryByRole('region', { name: 'Runner' });

async function finishedRunner(): Promise<HTMLElement> {
  await waitFor(() => expect(screen.getByRole('button', { name: 'Run again' })).toBeTruthy());
  return runner()!;
}

describe('runner entry points', () => {
  it('⌘⇧R runs the active file in place of the response panel', async () => {
    await openWorkspace();
    await openCatalog();
    const run = vi.spyOn(mock.ipc, 'run');
    await fireEvent.keyDown(window, { key: 'R', code: 'KeyR', metaKey: true, shiftKey: true });
    await finishedRunner();
    expect(run.mock.calls[0][0].paths).toEqual([`${MOCK_ROOT}/catalog.http`]);
    expect(screen.queryByRole('region', { name: 'Runner' })).toBeTruthy();
  });

  it('the tab bar button runs the active file', async () => {
    await openWorkspace();
    await openCatalog();
    const run = vi.spyOn(mock.ipc, 'run');
    await fireEvent.click(screen.getByRole('button', { name: /Test file/ }));
    await finishedRunner();
    expect(run.mock.calls[0][0].paths).toEqual([`${MOCK_ROOT}/catalog.http`]);
  });

  it('"Test" in the sidebar context menu runs a file', async () => {
    await openWorkspace();
    const run = vi.spyOn(mock.ipc, 'run');
    await fireEvent.contextMenu(screen.getByRole('button', { name: /^auth\.http/ }));
    await fireEvent.click(screen.getByRole('menuitem', { name: 'Test auth.http' }));
    await finishedRunner();
    expect(run.mock.calls[0][0].paths).toEqual([`${MOCK_ROOT}/auth.http`]);
  });

  it('"Test" on a folder runs the folder, the menu opens from the keyboard', async () => {
    await openWorkspace();
    const run = vi.spyOn(mock.ipc, 'run');
    const folder = screen.getByRole('button', { name: 'shelves' });
    folder.focus();
    await fireEvent.keyDown(folder, { key: 'F10', shiftKey: true });
    const item = screen.getByRole('menuitem', { name: 'Test shelves/' });
    expect(document.activeElement).toBe(item);
    await fireEvent.keyDown(item, { key: 'Escape' });
    expect(screen.queryByRole('menu')).toBeNull();
    expect(document.activeElement).toBe(folder);
    await fireEvent.keyDown(folder, { key: 'ContextMenu' });
    await fireEvent.click(screen.getByRole('menuitem', { name: 'Test shelves/' }));
    await finishedRunner();
    expect(run.mock.calls[0][0].paths).toEqual([`${MOCK_ROOT}/shelves`]);
  });
});

describe('leaving and reopening the runner', () => {
  it('Escape and the back link return to the response; "Last run" reopens it', async () => {
    await openWorkspace();
    await openCatalog();
    await fireEvent.click(screen.getByRole('button', { name: /Test file/ }));
    await finishedRunner();
    await fireEvent.keyDown(window, { key: 'Escape' });
    expect(runner()).toBeNull();
    const lastRun = screen.getByRole('button', { name: /Show the last run of catalog\.http/ });
    await waitFor(() => expect(document.activeElement).toBe(lastRun));
    await fireEvent.click(lastRun);
    expect(runner()).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: 'Back to the response (⎋)' }));
    expect(runner()).toBeNull();
    expect(screen.getByRole('button', { name: /Show the last run of catalog\.http/ })).toBeTruthy();
  });

  it('a row click opens its file with the cursor on the request and keeps the runner', async () => {
    await openWorkspace();
    await fireEvent.contextMenu(screen.getByRole('button', { name: 'shelves' }));
    await fireEvent.click(screen.getByRole('menuitem', { name: 'Test shelves/' }));
    await finishedRunner();
    await fireEvent.click(screen.getByRole('button', { name: /Unreachable mirror, error/ }));
    await waitFor(() => expect(screen.getByRole('tab', { name: /shelves\.http/, selected: true })).toBeTruthy());
    expect(runner()).toBeTruthy();
  });
});
