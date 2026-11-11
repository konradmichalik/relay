// Column visibility and widths, persisted per workspace; the narrow layout switch below 1100 px.
import {
  clampResponse,
  clampSidebar,
  clampSplit,
  DEFAULT_LAYOUT,
  isLayoutPrefs,
  isNarrow,
  layoutKey,
  type LayoutPrefs,
} from './layout';
import { readJson, writeJson } from './storage';

export class LayoutStore {
  prefs = $state<LayoutPrefs>({ ...DEFAULT_LAYOUT });
  windowWidth = $state(typeof window === 'undefined' ? 1440 : window.innerWidth);
  /** The sidebar overlay of the narrow layout, independent of the wide sidebar setting. */
  overlayOpen = $state(false);
  narrow = $derived(isNarrow(this.windowWidth));
  #root: string | null = null;

  load(root: string | null): void {
    this.#root = root;
    this.prefs = readJson(layoutKey(root), { ...DEFAULT_LAYOUT }, isLayoutPrefs);
  }

  #set(patch: Partial<LayoutPrefs>): void {
    this.prefs = { ...this.prefs, ...patch };
    writeJson(layoutKey(this.#root), this.prefs);
  }

  toggleSidebar(): void {
    if (this.narrow) {
      this.overlayOpen = !this.overlayOpen;
      return;
    }
    this.#set({ sidebarVisible: !this.prefs.sidebarVisible });
  }

  toggleResponse(): void {
    this.#set({ responseVisible: !this.prefs.responseVisible });
  }

  setSidebarWidth(width: number): void {
    this.#set({ sidebarWidth: clampSidebar(width) });
  }

  setResponseWidth(width: number): void {
    const sidebar = this.prefs.sidebarVisible ? this.prefs.sidebarWidth : 0;
    this.#set({ responseWidth: clampResponse(width, this.windowWidth, sidebar) });
  }

  setSplit(split: number): void {
    this.#set({ split: clampSplit(split) });
  }
}
