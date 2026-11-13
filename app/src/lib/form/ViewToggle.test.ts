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
