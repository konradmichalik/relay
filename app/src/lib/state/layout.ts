// Window layout rules (concept §6.2, §6.7 "Narrow window"): three columns from 1100 px, below
// that the response moves under the editor and the sidebar becomes an overlay.
import { isRecord } from './storage';

export const NARROW_BELOW = 1100;
export const SIDEBAR_MIN = 160;
export const SIDEBAR_MAX = 400;
export const EDITOR_MIN = 480;
export const RESPONSE_MIN = 360;
/** The gap between the cards and to the window edge in px; `--card-gap` in tokens.css is the same number. */
export const CARD_GAP = 10;
export const SPLIT_MIN = 0.2;
export const SPLIT_MAX = 0.8;

export interface LayoutPrefs {
  sidebarVisible: boolean;
  responseVisible: boolean;
  sidebarWidth: number;
  responseWidth: number;
  /** Editor share of the height in the narrow layout. */
  split: number;
}

export const DEFAULT_LAYOUT: LayoutPrefs = {
  sidebarVisible: true,
  responseVisible: true,
  sidebarWidth: 224,
  responseWidth: 480,
  split: 0.5,
};

export function isNarrow(windowWidth: number): boolean {
  return windowWidth < NARROW_BELOW;
}

const clamp = (value: number, min: number, max: number): number => Math.min(max, Math.max(min, value));

export function clampSidebar(width: number): number {
  return clamp(Math.round(width), SIDEBAR_MIN, SIDEBAR_MAX);
}

/** Editor margin, gap between the cards and response margin (three gaps), plus the editor card's two border pixels. */
const CARD_CHROME = 3 * CARD_GAP + 2;

/** The response may take what is left after the sidebar, the editor minimum and the card gaps. */
export function clampResponse(width: number, windowWidth: number, sidebarWidth: number): number {
  const max = Math.max(RESPONSE_MIN, windowWidth - sidebarWidth - EDITOR_MIN - CARD_CHROME);
  return clamp(Math.round(width), RESPONSE_MIN, max);
}

export function clampSplit(split: number): number {
  return clamp(split, SPLIT_MIN, SPLIT_MAX);
}

export function layoutKey(root: string | null): string {
  return `relay.layout.${root ?? '-'}`;
}

export function isLayoutPrefs(value: unknown): value is LayoutPrefs {
  return (
    isRecord(value) &&
    typeof value.sidebarVisible === 'boolean' &&
    typeof value.responseVisible === 'boolean' &&
    typeof value.sidebarWidth === 'number' &&
    typeof value.responseWidth === 'number' &&
    typeof value.split === 'number'
  );
}
