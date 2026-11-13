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

describe('AppMark glyph', () => {
  it('drops the dark tile so the arrow stays readable at title bar size, in light and dark mode', () => {
    const tile = render(AppMark, { size: 40 }).container.querySelector('svg.app-mark');
    expect(tile?.querySelector('rect')).not.toBeNull();
    const { container } = render(AppMark, { size: 20, glyph: true });
    const mark = container.querySelectorAll('svg.app-mark')[1] ?? container.querySelector('svg.app-mark');
    expect(mark?.querySelector('rect')).toBeNull();
    expect(mark?.getAttribute('aria-hidden')).toBe('true');
    expect(mark?.querySelector('path')?.getAttribute('style')).toContain('var(--action)');
  });
});

describe('where the mark appears', () => {
  it('shows the arrow on the welcome screen instead of the letters "r/"', () => {
    const terminal = new TerminalStore(new MockIpc({ stepDelayMs: 0 }));
    const { container } = render(Welcome, { recent: [], terminal, onOpen: vi.fn(), onOpenRecent: vi.fn(), onOpenExample: vi.fn() });
    expect(container.querySelector('.brand svg.app-mark')).not.toBeNull();
    expect(screen.queryByText('r/')).toBeNull();
  });

  it('draws the dot and arrow, without the tile, large and faint in the corner of the welcome screen', () => {
    const terminal = new TerminalStore(new MockIpc({ stepDelayMs: 0 }));
    const { container } = render(Welcome, { recent: [], terminal, onOpen: vi.fn(), onOpenRecent: vi.fn(), onOpenExample: vi.fn() });
    const watermark = container.querySelector('.watermark');
    expect(watermark?.getAttribute('aria-hidden')).toBe('true');
    const mark = watermark?.querySelector('svg.app-mark');
    expect(mark).not.toBeNull();
    expect(mark?.querySelector('rect')).toBeNull();
    expect(mark?.getAttribute('width')).toBe('360');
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
