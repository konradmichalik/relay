// @vitest-environment jsdom
/// <reference types="node" />
import { readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { tooltip, TOOLTIP_DELAY_MS } from './tooltip';

const shown = (): HTMLElement | null => document.querySelector('[role="tooltip"]');

function trigger(text: string | null = 'Save body …'): { button: HTMLButtonElement; destroy: () => void } {
  const button = document.createElement('button');
  document.body.append(button);
  const action = tooltip(button, text);
  return { button, destroy: () => action?.destroy?.() };
}

beforeEach(() => vi.useFakeTimers());
afterEach(() => {
  vi.useRealTimers();
  document.body.innerHTML = '';
});

describe('tooltip', () => {
  it('shows after a short pointer delay and hides when the pointer leaves', () => {
    const { button } = trigger();
    button.dispatchEvent(new Event('pointerenter'));
    expect(shown()).toBeNull();
    vi.advanceTimersByTime(TOOLTIP_DELAY_MS);
    expect(shown()?.textContent).toBe('Save body …');
    button.dispatchEvent(new Event('pointerleave'));
    expect(shown()).toBeNull();
  });

  it('shows at once on keyboard focus, which is what a title attribute never did, and hides on blur', () => {
    const { button } = trigger();
    button.dispatchEvent(new Event('focus'));
    expect(shown()?.textContent).toBe('Save body …');
    button.dispatchEvent(new Event('blur'));
    expect(shown()).toBeNull();
  });

  it('stays quiet when focus comes from a click', () => {
    const { button } = trigger();
    button.dispatchEvent(new Event('pointerdown'));
    button.dispatchEvent(new Event('focus'));
    expect(shown()).toBeNull();
  });

  it('describes the trigger while it is shown, and Escape closes it', () => {
    const { button } = trigger();
    button.dispatchEvent(new Event('focus'));
    expect(button.getAttribute('aria-describedby')).toBe(shown()?.id);
    button.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true }));
    expect(shown()).toBeNull();
    expect(button.hasAttribute('aria-describedby')).toBe(false);
  });

  it('keeps a description the element already has, and gives it back afterwards', () => {
    const { button } = trigger();
    button.setAttribute('aria-describedby', 'own-hint');
    button.dispatchEvent(new Event('focus'));
    expect(button.getAttribute('aria-describedby')?.split(' ')).toEqual(['own-hint', shown()?.id]);
    button.dispatchEvent(new Event('blur'));
    expect(button.getAttribute('aria-describedby')).toBe('own-hint');
  });

  it('adds no description when the label already says it', () => {
    const { button } = trigger();
    button.setAttribute('aria-label', 'Save body …');
    button.dispatchEvent(new Event('focus'));
    expect(shown()?.textContent).toBe('Save body …');
    expect(button.hasAttribute('aria-describedby')).toBe(false);
  });

  it('does not show for an element that left the page while the pointer timer ran', () => {
    const { button } = trigger();
    button.dispatchEvent(new Event('pointerenter'));
    button.remove();
    vi.advanceTimersByTime(TOOLTIP_DELAY_MS);
    expect(shown()).toBeNull();
  });

  it('closes when the element it belongs to is removed while it shows', () => {
    const { button } = trigger();
    button.dispatchEvent(new Event('focus'));
    expect(shown()).not.toBeNull();
    button.remove();
    document.dispatchEvent(new Event('scroll'));
    window.dispatchEvent(new Event('resize'));
    expect(shown()).toBeNull();
  });

  it('shows one tooltip at a time and none for an empty text', () => {
    const first = trigger('First');
    const second = trigger('Second');
    first.button.dispatchEvent(new Event('focus'));
    second.button.dispatchEvent(new Event('focus'));
    expect(document.querySelectorAll('[role="tooltip"]')).toHaveLength(1);
    expect(shown()?.textContent).toBe('Second');
    const empty = trigger(null);
    empty.button.dispatchEvent(new Event('focus'));
    expect(shown()?.textContent).toBe('Second');
  });

  it('follows a text that changes while it is shown, and goes away with its element', () => {
    const button = document.createElement('button');
    document.body.append(button);
    const action = tooltip(button, 'Copy');
    button.dispatchEvent(new Event('focus'));
    action?.update?.('Copied');
    expect(shown()?.textContent).toBe('Copied');
    action?.destroy?.();
    expect(shown()).toBeNull();
  });
});

// A native `title` shows for the mouse only; controls use the `tooltip` action (docs/implementation.md §13).
describe('tooltips in components', () => {
  const files: string[] = [];
  const walk = (dir: string): void => {
    for (const entry of readdirSync(dir)) {
      const path = join(dir, entry);
      if (statSync(path).isDirectory()) walk(path);
      else if (path.endsWith('.svelte')) files.push(path);
    }
  };
  walk('src');
  // `title` is a prop of EmptyState and the accessible name of an iframe, not a tooltip.
  const ALLOWED_TAGS = ['iframe', 'EmptyState'];

  it('uses no native title attribute on controls', () => {
    const offenders: string[] = [];
    for (const file of files) {
      const text = readFileSync(file, 'utf8');
      for (const match of text.matchAll(/\stitle=[{"]/g)) {
        const open = text.lastIndexOf('<', match.index);
        const tag = /^[\w.]+/.exec(text.slice(open + 1))?.[0] ?? '';
        if (!ALLOWED_TAGS.includes(tag)) offenders.push(`${file}: <${tag}>`);
      }
    }
    expect(offenders).toEqual([]);
  });
});
