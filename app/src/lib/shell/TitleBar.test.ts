// @vitest-environment jsdom
import { fireEvent, render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { registerCommand } from '../commands';
import TitleBar from './TitleBar.svelte';

const props = { sidebarHidden: false, environments: [], environment: null, environmentRequest: 0, onSelectEnvironment: () => {} };

// The toolbar of the Signal boards: search in the middle, environment on the right. The workspace and
// the sidebar switch live in the sidebar, which reaches to the top of the window.
let stop: (() => void) | null = null;
afterEach(() => {
  stop?.();
  stop = null;
});

describe('TitleBar toolbar', () => {
  it('opens the settings from a button at the right, so they are not only behind ⌘, and the menu', async () => {
    const open = vi.fn();
    stop = registerCommand('app.settings', open);
    render(TitleBar, props);
    await fireEvent.click(screen.getByRole('button', { name: 'Settings (⌘,)' }));
    expect(open).toHaveBeenCalledOnce();
  });

  it('holds the search and the environment and no workspace button', () => {
    render(TitleBar, props);
    expect(screen.getByRole('button', { name: 'Jump to request, command or variable' })).toBeTruthy();
    expect(screen.getByRole('button', { name: /^Switch environment/ })).toBeTruthy();
    expect(screen.queryByRole('button', { name: /^Switch workspace/ })).toBeNull();
  });

  it('shows the sidebar switch only while the sidebar is hidden, with room for the window controls', () => {
    const { unmount } = render(TitleBar, props);
    expect(screen.queryByRole('button', { name: 'Toggle sidebar (⌘B)' })).toBeNull();
    expect(document.querySelector('.titlebar')?.classList.contains('clear-controls')).toBe(false);
    unmount();
    render(TitleBar, { ...props, sidebarHidden: true });
    expect(screen.getByRole('button', { name: 'Toggle sidebar (⌘B)' })).toBeTruthy();
    expect(document.querySelector('.titlebar')?.classList.contains('clear-controls')).toBe(true);
  });
});
