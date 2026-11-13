// @vitest-environment jsdom
import { render, screen } from '@testing-library/svelte';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { MockIpc } from '../ipc/mock';
import { MOCK_ROOT } from '../ipc/mock-data';
import { AppState } from '../state/app.svelte';
import { fakeIpc } from '../state/fakeIpc';
import { TerminalStore } from '../state/terminal.svelte';
import AppMark from './AppMark.svelte';
import Settings from './Settings.svelte';
import Welcome from './Welcome.svelte';

afterEach(() => {
  localStorage.clear();
  sessionStorage.clear();
});

describe('AppMark', () => {
  it('draws the arrow at the given size and stays out of the accessibility tree', () => {
    const { container } = render(AppMark, { size: 40 });
    const mark = container.querySelector('svg.app-mark');
    expect(mark?.getAttribute('aria-hidden')).toBe('true');
    expect(mark?.getAttribute('width')).toBe('40');
    expect(mark?.getAttribute('height')).toBe('40');
  });
});

describe('where the mark appears', () => {
  it('shows the arrow on the welcome screen instead of the letters "r/"', () => {
    const terminal = new TerminalStore(new MockIpc({ stepDelayMs: 0 }));
    const { container } = render(Welcome, { recent: [], terminal, onOpen: vi.fn(), onOpenRecent: vi.fn(), onOpenExample: vi.fn() });
    expect(container.querySelector('.brand svg.app-mark')).not.toBeNull();
    expect(screen.queryByText('r/')).toBeNull();
  });

  it('shows the arrow next to the name under Settings › About', async () => {
    const { ipc } = fakeIpc();
    const app = new AppState(ipc, vi.fn());
    await app.openFolder(MOCK_ROOT);
    await app.settings.show('about');
    const { container } = render(Settings, { settings: app.settings, trust: app.trust, terminal: app.terminal, workspaceName: 'bookshelf' });
    expect(container.querySelector('.identity svg.app-mark')).not.toBeNull();
  });
});
