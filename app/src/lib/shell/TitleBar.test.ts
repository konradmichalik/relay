// @vitest-environment jsdom
import { render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import TitleBar from './TitleBar.svelte';

const props = { sidebarHidden: false, environments: [], environment: null, environmentRequest: 0, onSelectEnvironment: () => {} };

// The toolbar of the Signal boards: search in the middle, environment on the right. The workspace and
// the sidebar switch live in the sidebar, which reaches to the top of the window.
describe('TitleBar toolbar', () => {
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
