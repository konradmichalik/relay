// Contrast of the colour tokens in every window variant (M2-11, concept §6.4): signal fills need
// 3:1 (WCAG 1.4.11) and text tokens 4.5:1 (WCAG 1.4.3) against content, bar and surface.
/// <reference types="node" />
import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';
import { CARD_GAP } from '../state/layout';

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

/** `fill` at 12 % over `surface`, the way `color-mix(in srgb, fill 12%, transparent)` lands on it. */
function tint(fill: string, surface: string): string {
  const mix = (i: number): string => {
    const value = Math.round(parseInt(fill.slice(i, i + 2), 16) * 0.12 + parseInt(surface.slice(i, i + 2), 16) * 0.88);
    return value.toString(16).padStart(2, '0');
  };
  return `#${mix(1)}${mix(3)}${mix(5)}`;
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
const TEXTS = ['ink', 'text', 'muted', 'ok-text', 'warn-text', 'risk-text', 'variable', ...METHODS];
// JSON keys, strings and numbers in the response body and the scripts of the editor. They sit on the
// card and on the raised active block, never on the bars: the light green drops to 4.40:1 on `bar`.
const SYNTAX = ['syntax-key', 'syntax-string', 'syntax-number'];
const SYNTAX_SURFACES = ['content', 'raised'];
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

  it.each(SYNTAX_SURFACES.flatMap((surface) => SYNTAX.map((colour) => [colour, surface])))('syntax %s on %s reaches 4.5:1', (colour, surface) => {
    expect(contrast(tokens[colour], tokens[surface])).toBeGreaterThanOrEqual(4.5);
  });

  it.each(SELECTION_TEXTS)('text %s on a highlighted row reaches 4.5:1', (text) => {
    expect(contrast(tokens[text], tokens.selection)).toBeGreaterThanOrEqual(4.5);
  });

  // The status tile and the check pill are a 12 % tint of the signal fill with the `-text` colour on
  // top. They only sit on `content` (the response card): on `raised` the light green drops to 4.35:1.
  it.each(['ok', 'warn', 'risk'])('keeps the %s tile text at 4.5:1 on its own tint', (tone) => {
    expect(contrast(tokens[`${tone}-text`], tint(tokens[tone], tokens.content))).toBeGreaterThanOrEqual(4.5);
  });

  it('keeps the neutral tile readable (ink on the selection tint)', () => {
    expect(contrast(tokens.ink, tokens.selection)).toBeGreaterThanOrEqual(4.5);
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

describe('geometry shared with the layout code', () => {
  it('keeps --card-gap equal to the gap the response width is computed with', () => {
    expect(css).toContain(`--card-gap: ${CARD_GAP}px;`);
  });

  it('draws the cards at the radius of the boards: 14 for cards, 12 for inner boxes, 8 for controls', () => {
    expect(css).toContain('--radius-card: 14px;');
    expect(css).toContain('--radius-l: 12px;');
    expect(css).toContain('--radius-m: 8px;');
  });
});

