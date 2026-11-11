// Path rules of the shell: new file names (empty folder actions) and what `relay open <path>`
// opens. The webview cannot stat a path, so a file is recognised by its extension.
import type { MessageKey } from '../i18n';

const HTTP_FILE = /\.(http|rest)$/i;

export const isHttpFile = (path: string): boolean => HTTP_FILE.test(path);

export type NameCheck = { ok: true; relative: string } | { ok: false; error: MessageKey };

/** A relative `.http` path inside the folder; `.http` is added when no extension is given. */
export function checkNewFileName(input: string): NameCheck {
  const name = input.trim();
  if (name === '') {
    return { ok: false, error: 'create.name.empty' };
  }
  const segments = name.split('/');
  if (name.startsWith('/') || segments.some((segment) => segment === '..' || segment === '')) {
    return { ok: false, error: 'create.name.outside' };
  }
  return { ok: true, relative: isHttpFile(name) ? name : `${name}.http` };
}

const trimSlash = (path: string): string => (path.length > 1 ? path.replace(/\/+$/, '') : path);

export function parentFolder(path: string): string {
  const index = trimSlash(path).lastIndexOf('/');
  return index <= 0 ? '/' : path.slice(0, index);
}

export interface OpenTarget {
  /** Folder to open as workspace; `null` keeps the open one. */
  root: string | null;
  /** File to open in a tab afterwards. */
  file: string | null;
}

/** A file inside the open folder opens in place; anything else opens its folder first. */
export function openTarget(path: string, currentRoot: string | null): OpenTarget {
  const target = trimSlash(path);
  if (!isHttpFile(target)) {
    return { root: target === currentRoot ? null : target, file: null };
  }
  const inside = currentRoot !== null && target.startsWith(`${trimSlash(currentRoot)}/`);
  return { root: inside ? null : parentFolder(target), file: target };
}
