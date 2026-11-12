// Settings › General › On launch, and the folder a language reload brings back. The choice is a
// webview convenience like the text size, so it lives in localStorage, never in a repository.
import type { RecentFolder } from '../ipc/contract';
import { readJson, writeJson } from './storage';

export const LAUNCH_BEHAVIOURS = ['welcome', 'reopen'] as const;
export type LaunchBehaviour = (typeof LAUNCH_BEHAVIOURS)[number];

const LAUNCH_KEY = 'relay.launch';
// sessionStorage survives a reload of this window but not a restart of the app.
const RELOAD_ROOT_KEY = 'relay.reloadRoot';

const isLaunch = (value: unknown): value is LaunchBehaviour => (LAUNCH_BEHAVIOURS as readonly unknown[]).includes(value);

export const readLaunch = (): LaunchBehaviour => readJson<LaunchBehaviour>(LAUNCH_KEY, 'welcome', isLaunch);

export function saveLaunch(launch: LaunchBehaviour): void {
  writeJson(LAUNCH_KEY, launch);
}

export function rememberReloadRoot(root: string | null): void {
  try {
    if (root === null) {
      globalThis.sessionStorage?.removeItem(RELOAD_ROOT_KEY);
    } else {
      globalThis.sessionStorage?.setItem(RELOAD_ROOT_KEY, root);
    }
  } catch {
    // Without storage the reload shows the start window; nothing is lost on disk.
  }
}

/** Reads and forgets the folder that was open before a reload. */
export function takeReloadRoot(): string | null {
  try {
    const root = globalThis.sessionStorage?.getItem(RELOAD_ROOT_KEY) ?? null;
    globalThis.sessionStorage?.removeItem(RELOAD_ROOT_KEY);
    return root;
  } catch {
    return null;
  }
}

/** The folder to open when the window starts, or `null` for the start window. */
export function startFolder(reloadRoot: string | null, launch: LaunchBehaviour, recent: readonly RecentFolder[]): string | null {
  if (reloadRoot !== null) {
    return reloadRoot;
  }
  return launch === 'reopen' ? (recent[0]?.root ?? null) : null;
}
