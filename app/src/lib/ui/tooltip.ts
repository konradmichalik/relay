// Tooltips that keyboard users get too: a `title` attribute only shows for the mouse. One shared
// element, shown after a short pointer delay or at once on keyboard focus, closed by leaving, blur,
// a click or Escape. The trigger is described by it while it shows (WCAG 1.4.13, 4.1.2).
import type { Action } from 'svelte/action';

export const TOOLTIP_DELAY_MS = 450;
const ID = 'relay-tooltip';
const GAP = 6;
const MARGIN = 8;

let layer: HTMLElement | null = null;
let owner: HTMLElement | null = null;
/** The description the owner had before the tooltip joined it. */
let before: string | null = null;

function ensureLayer(): HTMLElement {
  if (!layer || !layer.isConnected) {
    layer = document.createElement('div');
    layer.id = ID;
    layer.className = 'rl-tooltip';
    layer.setAttribute('role', 'tooltip');
    document.body.append(layer);
  }
  return layer;
}

function place(node: HTMLElement, tip: HTMLElement): void {
  const anchor = node.getBoundingClientRect();
  const width = tip.offsetWidth;
  const height = tip.offsetHeight;
  const left = Math.min(Math.max(anchor.left + anchor.width / 2 - width / 2, MARGIN), Math.max(MARGIN, window.innerWidth - width - MARGIN));
  const below = anchor.bottom + GAP;
  const top = below + height > window.innerHeight - MARGIN ? Math.max(MARGIN, anchor.top - height - GAP) : below;
  tip.style.left = `${Math.round(left)}px`;
  tip.style.top = `${Math.round(top)}px`;
}

function onKey(event: KeyboardEvent): void {
  if (event.key === 'Escape') hide();
}

function show(node: HTMLElement, text: string): void {
  hide();
  const tip = ensureLayer();
  tip.textContent = text;
  owner = node;
  before = node.getAttribute('aria-describedby');
  // A label that already says it needs no second reading as a description.
  if (node.getAttribute('aria-label') !== text) node.setAttribute('aria-describedby', before ? `${before} ${ID}` : ID);
  place(node, tip);
  document.addEventListener('keydown', onKey, true);
  window.addEventListener('scroll', hide, true);
  window.addEventListener('resize', hide);
}

function hide(): void {
  if (!owner) return;
  if (before === null) owner.removeAttribute('aria-describedby');
  else owner.setAttribute('aria-describedby', before);
  owner = null;
  before = null;
  layer?.remove();
  layer = null;
  document.removeEventListener('keydown', onKey, true);
  window.removeEventListener('scroll', hide, true);
  window.removeEventListener('resize', hide);
}

/**
 * Attaches a tooltip to an element built outside Svelte (the editor's widgets); returns the cleanup.
 * `text` is read each time, so a label that changes is always current.
 */
export function attachTooltip(node: HTMLElement, text: () => string | null | undefined): () => void {
  let timer: ReturnType<typeof setTimeout> | undefined;
  let pointerFocus = false;
  const open = (): void => {
    // A widget redrawn while the pointer timer ran is gone: there is nothing left to point at.
    if (!node.isConnected) return;
    const value = text();
    if (value) show(node, value);
  };
  const cancel = (): void => {
    clearTimeout(timer);
    if (owner === node) hide();
  };
  const enter = (event: Event): void => {
    if ((event as PointerEvent).pointerType === 'touch') return;
    clearTimeout(timer);
    timer = setTimeout(open, TOOLTIP_DELAY_MS);
  };
  const down = (): void => {
    pointerFocus = true;
    cancel();
  };
  const focus = (): void => {
    if (pointerFocus) {
      pointerFocus = false;
      return;
    }
    open();
  };
  const listeners: [string, EventListener][] = [
    ['pointerenter', enter],
    ['pointerleave', cancel],
    ['pointerdown', down],
    ['focus', focus],
    ['blur', cancel],
  ];
  for (const [type, listener] of listeners) node.addEventListener(type, listener);
  return () => {
    cancel();
    for (const [type, listener] of listeners) node.removeEventListener(type, listener);
  };
}

export const tooltip: Action<HTMLElement, string | null | undefined> = (node, initial) => {
  let text = initial;
  const detach = attachTooltip(node, () => text);
  return {
    update(next) {
      text = next;
      if (owner === node) {
        if (next) {
          ensureLayer().textContent = next;
          place(node, ensureLayer());
        } else hide();
      }
    },
    destroy: detach,
  };
};
