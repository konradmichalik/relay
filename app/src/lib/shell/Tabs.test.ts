// @vitest-environment jsdom
import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import type { Tab } from '../state/tabs.svelte';
import Tabs from './Tabs.svelte';

// jsdom has no layout: the tab list measures its width with a ResizeObserver.
globalThis.ResizeObserver = class {
  observe(): void {}
  unobserve(): void {}
  disconnect(): void {}
};

const tab = (path: string, over: Record<string, unknown> = {}): Tab => ({ path, preview: false, text: 'GET /\n', baseText: 'GET /\n', baseHash: 'h', loaded: true, ...over }) as unknown as Tab;

function setup(activePath = '/w/a.http') {
  const onCopyPath = vi.fn();
  const result = render(Tabs, {
    tabs: [tab('/w/a.http'), tab('/w/b.http', { preview: true })],
    activePath,
    allTabsRequest: 0,
    testing: false,
    onActivate: vi.fn(),
    onClose: vi.fn(),
    onCloseOthers: vi.fn(),
    onCloseToTheRight: vi.fn(),
    onCopyPath,
  });
  return { ...result, onCopyPath };
}

describe('Tabs as chips', () => {
  it('puts a file icon in front of every tab name, decorative', () => {
    const { container } = setup();
    const labels = container.querySelectorAll('.tab .label');
    expect(labels).toHaveLength(2);
    for (const label of labels) {
      const icon = label.querySelector('.ico svg');
      expect(icon).not.toBeNull();
      expect(icon?.getAttribute('aria-hidden')).toBe('true');
    }
  });

  it('marks the selected tab and names the preview tab for assistive tech, in the same type as the others', () => {
    const { container } = setup();
    expect(container.querySelector('.tab.selected .name')?.textContent).toBe('a.http');
    expect(container.querySelector('.tab.preview .name')?.textContent).toBe('b.http');
    expect([...container.querySelectorAll('.tab.preview .visually-hidden')].map((hidden) => hidden.textContent)).toContain('preview');
  });
});

describe('Tabs context menu', () => {
  it('copies the path of the tab that was clicked, along with the close actions', async () => {
    const { container, onCopyPath } = setup();
    await fireEvent.contextMenu(container.querySelectorAll('[role="tab"]')[1]);
    expect(screen.getAllByRole('menuitem').map((item) => item.textContent?.trim())).toEqual([
      'Close',
      'Close others',
      'Close to the right',
      'Copy path',
    ]);
    const bare = screen.getAllByRole('menuitem').filter((item) => !item.querySelector('svg.icon'));
    expect(bare).toEqual([]);
    await fireEvent.click(screen.getByRole('menuitem', { name: 'Copy path' }));
    expect(onCopyPath).toHaveBeenCalledWith('/w/b.http');
  });
});
