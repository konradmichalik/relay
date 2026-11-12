// Theme, text size and font (Settings › Appearance): root attributes and variables switch the
// tokens; stored per app, never per workspace. Contrast and motion follow the system.
import { readJson, writeJson } from './storage';

export const THEMES = ['system', 'light', 'dark'] as const;
export type Theme = (typeof THEMES)[number];

const THEME_KEY = 'relay.theme';

const isTheme = (value: unknown): value is Theme => (THEMES as readonly unknown[]).includes(value);

export const readTheme = (): Theme => readJson<Theme>(THEME_KEY, 'system', isTheme);

/** `data-theme` on the root picks the token set in tokens.css; without it the system decides. */
export function applyTheme(theme: Theme, root: HTMLElement | undefined = globalThis.document?.documentElement): void {
  if (!root) return;
  if (theme === 'system') {
    delete root.dataset.theme;
  } else {
    root.dataset.theme = theme;
  }
}

export function saveTheme(theme: Theme): void {
  writeJson(THEME_KEY, theme);
  applyTheme(theme);
}

export const TEXT_SIZES = ['small', 'default', 'large'] as const;
export type TextSize = (typeof TEXT_SIZES)[number];

const TEXT_SIZE_KEY = 'relay.textSize';
const SCALE: Record<TextSize, number> = { small: 0.92, default: 1, large: 1.16 };

const isTextSize = (value: unknown): value is TextSize => (TEXT_SIZES as readonly unknown[]).includes(value);

export const readTextSize = (): TextSize => readJson<TextSize>(TEXT_SIZE_KEY, 'default', isTextSize);

export function applyTextSize(size: TextSize, root: HTMLElement | undefined = globalThis.document?.documentElement): void {
  root?.style.setProperty('--text-scale', String(SCALE[size]));
}

export function saveTextSize(size: TextSize): void {
  writeJson(TEXT_SIZE_KEY, size);
  applyTextSize(size);
}

// Font (D8, docs/implementation.md): bundled IBM Plex or the macOS system fonts, to compare both
// in daily use. `data-font` on the root switches the font tokens in tokens.css.
export const FONTS = ['plex', 'system'] as const;
export type Font = (typeof FONTS)[number];

const FONT_KEY = 'relay.font';

const isFont = (value: unknown): value is Font => (FONTS as readonly unknown[]).includes(value);

export const readFont = (): Font => readJson<Font>(FONT_KEY, 'plex', isFont);

export function applyFont(font: Font, root: HTMLElement | undefined = globalThis.document?.documentElement): void {
  if (root) root.dataset.font = font;
}

export function saveFont(font: Font): void {
  writeJson(FONT_KEY, font);
  applyFont(font);
}
