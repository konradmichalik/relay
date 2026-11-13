// Contrast of the colour tokens in every window variant (M2-11, concept §6.4): signal fills need
// 3:1 (WCAG 1.4.11) and text tokens 4.5:1 (WCAG 1.4.3) against content, bar and surface.
/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

// Read from disk: vitest replaces CSS imports, `?raw` included, with an empty string.
const css = readFileSync(new URL('./tokens.css', import.meta.url), 'utf8');

type Tokens = Record<string, string>;

/** The `--name: #hex` declarations of the first `selector {` block after `header`. */
function rootBlock(header: string, selector = ':root'): Tokens {
  const start = css.indexOf(header);
  if (start < 0) throw new Error(`no block ${header}`);
  const open = css.indexOf(`${selector} {`, start);
  if (open < 0) throw new Error(`no ${selector} after ${header}`);
  const body = css.slice(open, css.indexOf('}', open));
  return Object.fromEntries([...body.matchAll(/--([\w-]+):\s*(#[0-9a-f]{6});/gi)].map(([, name, hex]) => [name, hex]));
}

const SYSTEM_DARK = ":root:not([data-theme='light'])";
const FORCED_DARK = ":root[data-theme='dark']";

function luminance(hex: string): number {
  const channels = [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16) / 255);
  const [r, g, b] = channels.map((c) => (c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4));
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a: string, b: string): number {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
}

const light = rootBlock('/* "Graphite');
const dark = { ...light, ...rootBlock('@media (prefers-color-scheme: dark)', SYSTEM_DARK) };
const more = rootBlock('@media (prefers-contrast: more) {');
const lightMore = { ...light, ...more };
// Both media blocks match in dark mode with increased contrast; the dark one comes last.
const darkMore = { ...dark, ...more, ...rootBlock('@media (prefers-contrast: more) and (prefers-color-scheme: dark)', SYSTEM_DARK) };

describe('theme setting', () => {
  it('forces the same dark tokens the system dark mode uses', () => {
    expect(rootBlock(`${FORCED_DARK} {`, FORCED_DARK)).toEqual(rootBlock('@media (prefers-color-scheme: dark)', SYSTEM_DARK));
  });

  it('forces the same increased-contrast dark tokens', () => {
    const forced = rootBlock(`@media (prefers-contrast: more) {\n  ${FORCED_DARK}`, FORCED_DARK);
    expect(forced).toEqual(rootBlock('@media (prefers-contrast: more) and (prefers-color-scheme: dark)', SYSTEM_DARK));
  });
});

const VARIANTS: [string, Tokens][] = [
  ['light', light],
  ['dark', dark],
  ['light, increased contrast', lightMore],
  ['dark, increased contrast', darkMore],
];
// raised holds notes, the tab bar and the trust banner; text and focus rings sit on it too.
const SURFACES = ['content', 'bar', 'surface', 'raised'];
// env-production is the filled production chip and title line (concept §6.3).
const FILLS = ['ok', 'warn', 'risk', 'action', 'env-production'];
// method-* colour the HTTP method wherever it appears (owner decision, §13 of docs/implementation.md).
const METHODS = ['method-get', 'method-post', 'method-put', 'method-patch', 'method-delete'];
const TEXTS = ['ink', 'text', 'muted', 'ok-text', 'warn-text', 'risk-text', 'variable', 'code-string', ...METHODS];
// Highlighted rows (sidebar request, palette option, environment, settings section, menu item).
const SELECTION_TEXTS = ['ink', 'text', 'muted', 'risk-text', ...METHODS];

describe('contrast helper', () => {
  it('matches the WCAG reference values', () => {
    expect(contrast('#000000', '#ffffff')).toBeCloseTo(21, 5);
    expect(contrast('#777777', '#ffffff')).toBeCloseTo(4.48, 2);
  });
});

describe.each(VARIANTS)('%s tokens', (_name, tokens) => {
  it.each(SURFACES.flatMap((surface) => FILLS.map((fill) => [fill, surface])))('fill %s on %s reaches 3:1', (fill, surface) => {
    expect(contrast(tokens[fill], tokens[surface])).toBeGreaterThanOrEqual(3);
  });

  it('keeps white chip text on the production fill readable', () => {
    expect(contrast('#ffffff', tokens['env-production'])).toBeGreaterThanOrEqual(4.5);
  });

  it.each(SURFACES.flatMap((surface) => TEXTS.map((text) => [text, surface])))('text %s on %s reaches 4.5:1', (text, surface) => {
    expect(contrast(tokens[text], tokens[surface])).toBeGreaterThanOrEqual(4.5);
  });

  it.each(SELECTION_TEXTS)('text %s on a highlighted row reaches 4.5:1', (text) => {
    expect(contrast(tokens[text], tokens.selection)).toBeGreaterThanOrEqual(4.5);
  });

  // The status figure of the response tile is 22 px bold, large text (WCAG 1.4.3): 3:1 is enough.
  it.each(['ok', 'warn', 'risk'])('keeps the status figure on the %s fill at 3:1', (fill) => {
    expect(contrast(tokens['on-action'], tokens[fill])).toBeGreaterThanOrEqual(3);
  });

  it('keeps the neutral status figure readable (ink on content)', () => {
    expect(contrast(tokens.content, tokens.ink)).toBeGreaterThanOrEqual(4.5);
  });

  it('keeps white text on the action fill readable', () => {
    expect(contrast(tokens['on-action'], tokens.action)).toBeGreaterThanOrEqual(4.5);
  });
});

describe('increased contrast', () => {
  it('makes lines and muted text stronger than the default', () => {
    for (const [base, more] of [
      [light, lightMore],
      [dark, darkMore],
    ]) {
      expect(contrast(more.line, more.content)).toBeGreaterThan(contrast(base.line, base.content));
      expect(contrast(more.muted, more.content)).toBeGreaterThan(contrast(base.muted, base.content));
    }
  });
});
