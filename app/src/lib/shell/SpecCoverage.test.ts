// @vitest-environment jsdom
import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import type { SpecCoverage as Coverage, SpecEndpoint } from '../ipc/contract';
import { MockIpc } from '../ipc/mock';
import { SpecStore } from '../state/spec.svelte';
import SpecCoverage from './SpecCoverage.svelte';

const STATUS: SpecEndpoint = { specId: 'https://s', method: 'GET', path: '/status', summary: 'Server status', operationId: null, deprecated: false };

describe('SpecCoverage', () => {
  it('names the count and lists the endpoints without requests on demand', async () => {
    const onCreate = vi.fn();
    render(SpecCoverage, { coverage: { covered: 12, total: 13, uncovered: [STATUS] }, onCreate });

    const toggle = screen.getByRole('button', { name: '12 of 13 endpoints have requests' });
    expect(toggle.getAttribute('aria-expanded')).toBe('false');
    await fireEvent.click(toggle);
    expect(toggle.getAttribute('aria-expanded')).toBe('true');

    await fireEvent.click(screen.getByRole('button', { name: 'Append a request for GET /status to the active file, Server status' }));
    expect(onCreate).toHaveBeenCalledWith(STATUS);
  });

  it('closes the list with Escape and returns focus to the count', async () => {
    render(SpecCoverage, { coverage: { covered: 0, total: 1, uncovered: [STATUS] }, onCreate: () => {} });
    const toggle = screen.getByRole('button', { name: /0 of 1 endpoints/ });
    await fireEvent.click(toggle);
    const item = screen.getByRole('button', { name: /GET \/status/ });
    item.focus();

    await fireEvent.keyDown(item, { key: 'Escape' });
    expect(toggle.getAttribute('aria-expanded')).toBe('false');
    expect(document.activeElement).toBe(toggle);
  });

  it('is plain text when every endpoint has a request, and absent without specs', () => {
    const full: Coverage = { covered: 3, total: 3, uncovered: [] };
    const { container, unmount } = render(SpecCoverage, { coverage: full, onCreate: () => {} });
    expect(screen.getByText('3 of 3 endpoints have requests').tagName).toBe('P');
    unmount();
    expect(render(SpecCoverage, { coverage: null, onCreate: () => {} }).container.textContent).toBe('');
    expect(container.querySelector('button')).toBeNull();
  });
});

describe('SpecStore coverage', () => {
  it('asks only when specs are loaded and keeps the latest answer', async () => {
    const ipc = new MockIpc({ stepDelayMs: 0 });
    const store = new SpecStore(ipc);
    await store.loadCoverage('local');
    expect(store.coverage).toBeNull();

    await store.open();
    await store.loadCoverage('local');
    expect(store.coverage).toMatchObject({ uncovered: [] });
    expect(store.coverage?.total).toBe(store.endpoints.length);
  });
});
