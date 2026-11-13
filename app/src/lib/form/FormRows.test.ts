// @vitest-environment jsdom
import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import FormRows from './FormRows.svelte';

const rows = (...names: string[]) => names.map((name) => ({ name, value: `${name}-value` }));

function setup(initial = rows('Accept', 'Authorization', 'Cache-Control')) {
  const onMove = vi.fn(async () => true);
  const onRemove = vi.fn(async () => true);
  const props = { kind: 'header' as const, rows: initial, draft: false, onDraft: vi.fn(), onSet: vi.fn(), onAdd: vi.fn(async () => true), onRemove, onMove };
  const result = render(FormRows, props);
  return { ...result, onMove, onRemove, props };
}

describe('FormRows', () => {
  it('names every field after its row', () => {
    setup(rows('Accept', ''));
    expect(screen.getByRole('textbox', { name: 'Header name, Accept' })).toBeTruthy();
    expect(screen.getByRole('textbox', { name: 'Header value, Accept' })).toBeTruthy();
    expect(screen.getByRole('textbox', { name: 'Header value, entry 2' })).toBeTruthy();
  });

  it('keeps focus on the moved row, also when it reaches the edge', async () => {
    const { onMove, rerender, props } = setup();
    const up = screen.getByRole('button', { name: 'Move Authorization up' });
    up.focus();
    await fireEvent.click(up);
    expect(onMove).toHaveBeenCalledWith(1, 0);
    await rerender({ ...props, rows: rows('Authorization', 'Accept', 'Cache-Control') });
    const moved = screen.getByRole('button', { name: 'Move Authorization up' });
    expect(document.activeElement).toBe(moved);
    expect(moved.getAttribute('aria-disabled')).toBe('true');
    await fireEvent.click(moved);
    expect(onMove).toHaveBeenCalledOnce();
  });

  it('moves focus to the next remove button, or to Add after the last row', async () => {
    const { rerender, props, onRemove } = setup();
    await fireEvent.click(screen.getByRole('button', { name: 'Remove Authorization' }));
    expect(onRemove).toHaveBeenCalledWith(1);
    await rerender({ ...props, rows: rows('Accept', 'Cache-Control') });
    expect(document.activeElement).toBe(screen.getByRole('button', { name: 'Remove Cache-Control' }));

    await fireEvent.click(screen.getByRole('button', { name: 'Remove Cache-Control' }));
    await rerender({ ...props, rows: rows('Accept') });
    expect(document.activeElement).toBe(screen.getByRole('button', { name: /Add/ }));
  });
});
