// @vitest-environment jsdom
import { render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { MOCK_ROOT } from '../ipc/mock-data';
import { AppState } from '../state/app.svelte';
import { fakeIpc } from '../state/fakeIpc';
import Sidebar from './Sidebar.svelte';

afterEach(() => {
  localStorage.clear();
  sessionStorage.clear();
});

async function open(): Promise<AppState> {
  const app = new AppState(fakeIpc().ipc, vi.fn());
  await app.openFolder(MOCK_ROOT);
  return app;
}

describe('Sidebar workspace card', () => {
  it('names the workspace with its parent folder and file count, and carries the app mark', async () => {
    const app = await open();
    render(Sidebar, { app });
    const card = screen.getByRole('button', { name: /^Switch workspace/ });
    expect(card.querySelector('.name')?.textContent).toBe('bookshelf');
    expect(card.querySelector('.meta')?.textContent).toBe(`mock · ${app.workspace.workspace?.files.length} files`);
    expect(card.querySelector('svg.app-mark')).not.toBeNull();
  });

  it('has the sidebar switch in its header, except as the narrow overlay', async () => {
    const app = await open();
    const { unmount } = render(Sidebar, { app });
    expect(screen.getByRole('button', { name: 'Toggle sidebar (⌘B)' })).toBeTruthy();
    unmount();
    render(Sidebar, { app, overlay: true });
    expect(screen.queryByRole('button', { name: 'Toggle sidebar (⌘B)' })).toBeNull();
  });

  it('says there is no folder before one is open', () => {
    const app = new AppState(fakeIpc().ipc, vi.fn());
    render(Sidebar, { app });
    expect(screen.getByRole('button', { name: /^Switch workspace/ }).querySelector('.name')?.textContent).toBe('No folder');
  });
});
