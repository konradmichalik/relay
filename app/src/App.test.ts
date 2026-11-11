// @vitest-environment jsdom
import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterEach, describe, expect, it } from 'vitest';
import App from './App.svelte';

// jsdom has no ResizeObserver; Svelte's bind:clientWidth needs one.
globalThis.ResizeObserver ??= class {
  observe(): void {}
  unobserve(): void {}
  disconnect(): void {}
};

function setWidth(width: number): void {
  Object.defineProperty(window, 'innerWidth', { configurable: true, value: width });
  window.dispatchEvent(new Event('resize'));
}

afterEach(() => setWidth(1024));

describe('App layout', () => {
  it('stacks the response under the editor below 1100 px', async () => {
    setWidth(1440);
    const { container } = render(App);
    const columns = container.querySelector('.columns');
    expect(columns?.classList.contains('narrow')).toBe(false);
    expect(screen.getByRole('navigation', { name: 'Files' })).toBeTruthy();
    await fireEvent.click(screen.getByRole('button', { name: /Open folder/ }));
    await waitFor(() => expect(screen.getByRole('separator', { name: 'Resize response panel' })).toBeTruthy());
    setWidth(1000);
    await waitFor(() => expect(columns?.classList.contains('narrow')).toBe(true));
    expect(screen.queryByRole('navigation', { name: 'Files' })).toBeNull();
    expect(screen.getByRole('separator', { name: 'Resize response panel' }).getAttribute('aria-orientation')).toBe('horizontal');
  });

  it('shows the first launch screen and opens the mock workspace', async () => {
    setWidth(1440);
    render(App);
    await fireEvent.click(screen.getByRole('button', { name: /Open folder/ }));
    await waitFor(() => expect(screen.getByRole('button', { name: 'Requests in catalog.http' })).toBeTruthy());
  });
});
