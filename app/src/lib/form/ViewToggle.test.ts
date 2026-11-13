// @vitest-environment jsdom
import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import ViewToggle from './ViewToggle.svelte';

describe('ViewToggle', () => {
  it('reports the view that was chosen', async () => {
    const onView = vi.fn();
    render(ViewToggle, { view: 'text', readOnly: false, onView });
    expect(screen.getByRole('button', { name: 'Text' }).getAttribute('aria-pressed')).toBe('true');
    await fireEvent.click(screen.getByRole('button', { name: 'Form' }));
    expect(onView).toHaveBeenLastCalledWith('form');
    await fireEvent.click(screen.getByRole('button', { name: 'Text' }));
    expect(onView).toHaveBeenLastCalledWith('text');
  });

  it('shows only icons, with the names as accessible names and tooltips', () => {
    render(ViewToggle, { view: 'text', readOnly: false, onView: vi.fn() });
    for (const name of ['Text', 'Form']) {
      const button = screen.getByRole('button', { name });
      expect(button.textContent?.trim()).toBe('');
      expect(button.querySelector('svg[aria-hidden="true"]')).not.toBeNull();
    }
  });

  it('shows an icon in each button, and the lock instead of the form icon for a read-only file', () => {
    const { unmount } = render(ViewToggle, { view: 'text', readOnly: false, onView: vi.fn() });
    const icons = ['Text', 'Form'].map((name) => screen.getByRole('button', { name }).querySelector('svg[aria-hidden="true"]')?.innerHTML);
    expect(icons.every((icon) => icon)).toBe(true);
    expect(icons[0]).not.toBe(icons[1]);
    unmount();
    render(ViewToggle, { view: 'text', readOnly: true, onView: vi.fn() });
    const lock = screen.getByRole('button', { name: /Form/ }).querySelectorAll('svg');
    expect(lock).toHaveLength(1);
    expect(lock[0].innerHTML).not.toBe(icons[1]);
  });

  it('keeps a read-only file in the text view and says why', async () => {
    const onView = vi.fn();
    render(ViewToggle, { view: 'form', readOnly: true, onView });
    const form = screen.getByRole('button', { name: /Form/ });
    expect(form.getAttribute('aria-disabled')).toBe('true');
    expect(form.getAttribute('aria-pressed')).toBe('false');
    expect(screen.getByRole('button', { name: 'Text' }).getAttribute('aria-pressed')).toBe('true');
    expect(document.getElementById(form.getAttribute('aria-describedby') ?? '')?.textContent).toBeTruthy();
    await fireEvent.click(form);
    expect(onView).not.toHaveBeenCalled();
  });
});
