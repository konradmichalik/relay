// Pure tab logic (concept §6.2, M2-05b): opening with a preview tab, closing, display names and
// overflow. The rune store in `tabs.svelte.ts` holds the buffers and calls these.

export interface TabRef {
  path: string;
  preview: boolean;
}

export const TAB_MAX_WIDTH = 168;
export const TAB_MIN_WIDTH = 72;

/**
 * Opens `path`. A preview open replaces the existing preview tab in place, a kept open turns an
 * existing preview tab of the same file into a normal one.
 */
export function openTab<T extends TabRef>(tabs: readonly T[], path: string, preview: boolean, create: () => T): T[] {
  const existing = tabs.findIndex((tab) => tab.path === path);
  if (existing >= 0) {
    if (preview || !tabs[existing].preview) {
      return [...tabs];
    }
    return tabs.map((tab, i) => (i === existing ? { ...tab, preview: false } : tab));
  }
  const created = { ...create(), path, preview };
  const previewIndex = preview ? tabs.findIndex((tab) => tab.preview) : -1;
  if (previewIndex >= 0) {
    return tabs.map((tab, i) => (i === previewIndex ? created : tab));
  }
  return [...tabs, created];
}

/** The tab that becomes active after closing `index`: the right neighbour, else the left one. */
export function nextActiveAfterClose(tabs: readonly TabRef[], index: number, activePath: string | null): string | null {
  const closing = tabs[index];
  if (!closing || closing.path !== activePath) {
    return activePath;
  }
  const neighbour = tabs[index + 1] ?? tabs[index - 1];
  return neighbour ? neighbour.path : null;
}

export function closeOthers<T extends TabRef>(tabs: readonly T[], index: number): T[] {
  return tabs.filter((_, i) => i === index);
}

export function closeToTheRight<T extends TabRef>(tabs: readonly T[], index: number): T[] {
  return tabs.slice(0, index + 1);
}

function parentSegments(path: string): string[] {
  const parts = path.split('/').filter(Boolean);
  return parts.slice(0, -1);
}

export function baseName(path: string): string {
  const parts = path.split('/').filter(Boolean);
  return parts[parts.length - 1] ?? path;
}

/**
 * Folder suffix for tabs with the same file name: the shortest run of parent folders that tells
 * them apart, `''` for unique names. Paths are `/`-separated (relative or absolute).
 */
export function folderSuffixes(paths: readonly string[]): string[] {
  return paths.map((path) => {
    const name = baseName(path);
    const twins = paths.filter((other) => other !== path && baseName(other) === name);
    if (twins.length === 0) {
      return '';
    }
    const own = parentSegments(path);
    for (let depth = 1; depth <= own.length; depth++) {
      const suffix = own.slice(-depth).join('/');
      const clash = twins.some((twin) => parentSegments(twin).slice(-depth).join('/') === suffix);
      if (!clash) {
        return suffix;
      }
    }
    return own.join('/');
  });
}

/** How many tabs fit into `width` px once each has shrunk to its minimum. */
export function fittingCount(width: number, minWidth = TAB_MIN_WIDTH): number {
  return Math.max(1, Math.floor(width / minWidth));
}

/**
 * Indices of the tabs shown in the bar, in order. The first `fit` tabs are shown; when the active
 * tab is beyond them it takes the last visible slot, so it always stays visible.
 */
export function visibleTabIndices(count: number, activeIndex: number, fit: number): number[] {
  const shown = Math.min(count, fit);
  const indices = Array.from({ length: shown }, (_, i) => i);
  if (activeIndex >= shown && activeIndex < count && shown > 0) {
    indices[shown - 1] = activeIndex;
  }
  return indices;
}

/** `⌘1` to `⌘8` pick that tab, `⌘9` the last one, as in browsers and editors. */
export function tabForDigit(count: number, digit: number): number | null {
  if (count === 0 || digit < 1 || digit > 9) {
    return null;
  }
  if (digit === 9) {
    return count - 1;
  }
  return digit <= count ? digit - 1 : null;
}

export function filterTabs(paths: readonly string[], query: string): number[] {
  const needle = query.trim().toLowerCase();
  return paths.flatMap((path, i) => (needle === '' || path.toLowerCase().includes(needle) ? [i] : []));
}
