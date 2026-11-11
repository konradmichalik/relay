// Text size (Settings › Appearance): one root variable scales the UI type tokens; stored per app,
// never per workspace. Theme and contrast follow the system and need no setting yet.
import { readJson, writeJson } from './storage';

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
