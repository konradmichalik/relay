// @vitest-environment jsdom
import { render } from '@testing-library/svelte';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import ResponseFooter from './ResponseFooter.svelte';

const NOW = Date.UTC(2026, 10, 13, 12, 0, 0);

beforeEach(() => {
  vi.useFakeTimers();
  vi.setSystemTime(NOW);
});
afterEach(() => vi.useRealTimers());

describe('ResponseFooter', () => {
  it('names the globals a handler set, as chips, and says when the response came', () => {
    const { container } = render(ResponseFooter, { globals: ['token', 'userId'], at: NOW });
    expect([...container.querySelectorAll('.chip')].map((chip) => chip.textContent)).toEqual(['token → global', 'userId → global']);
    expect(container.querySelector('.when')?.textContent).toBe('just now');
  });

  it('counts the time in minutes and hours', () => {
    const minutes = render(ResponseFooter, { globals: [], at: NOW - 5 * 60_000 });
    expect(minutes.container.querySelector('.when')?.textContent).toBe('5 minutes ago');
    minutes.unmount();
    const hours = render(ResponseFooter, { globals: [], at: NOW - 3 * 3_600_000 });
    expect(hours.container.querySelector('.when')?.textContent).toBe('3 hours ago');
  });

  it('keeps the time current while it is shown', async () => {
    const { container } = render(ResponseFooter, { globals: [], at: NOW });
    await vi.advanceTimersByTimeAsync(2 * 60_000);
    expect(container.querySelector('.when')?.textContent).toBe('2 minutes ago');
  });

  it('shows nothing without globals and without a time', () => {
    const { container } = render(ResponseFooter, { globals: [], at: null });
    expect(container.querySelector('.footer')).toBeNull();
  });
});
