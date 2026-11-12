// Pure helpers for the sidebar tree, buffers and external changes.
import type { ExternalChange, HttpFile } from '../ipc/contract';

export interface FolderNode {
  kind: 'folder';
  name: string;
  /** `/`-separated path relative to the workspace root, `''` for the root. */
  path: string;
  children: TreeNode[];
}

export interface FileNode {
  kind: 'file';
  name: string;
  file: HttpFile;
}

export type TreeNode = FolderNode | FileNode;

function sortNodes(nodes: TreeNode[]): TreeNode[] {
  // Folders first, then files, each alphabetically, like Finder's "Keep folders on top".
  return [...nodes].sort((a, b) => (a.kind === b.kind ? a.name.localeCompare(b.name) : a.kind === 'folder' ? -1 : 1));
}

function insert(folder: FolderNode, segments: string[], file: HttpFile): FolderNode {
  const [head, ...rest] = segments;
  if (rest.length === 0) {
    return { ...folder, children: [...folder.children, { kind: 'file', name: head, file }] };
  }
  const path = folder.path ? `${folder.path}/${head}` : head;
  const existing = folder.children.find((c): c is FolderNode => c.kind === 'folder' && c.name === head);
  const child = insert(existing ?? { kind: 'folder', name: head, path, children: [] }, rest, file);
  const others = folder.children.filter((c) => c !== existing);
  return { ...folder, children: [...others, child] };
}

function sortTree(folder: FolderNode): FolderNode {
  const children = folder.children.map((c) => (c.kind === 'folder' ? sortTree(c) : c));
  return { ...folder, children: sortNodes(children) };
}

export function buildTree(files: readonly HttpFile[]): FolderNode {
  const root: FolderNode = { kind: 'folder', name: '', path: '', children: [] };
  const filled = files.reduce((tree, file) => insert(tree, file.relative.split('/').filter(Boolean), file), root);
  return sortTree(filled);
}

export type ExternalAction = 'none' | 'reload' | 'conflict';

export function externalAction(change: ExternalChange): ExternalAction {
  switch (change) {
    case 'unchanged':
      return 'none';
    case 'reloadSilently':
      return 'reload';
    case 'conflict':
      return 'conflict';
  }
}

/** Trailing file name of an absolute or relative path, for messages. */
export function fileName(path: string): string {
  return path.split(/[\\/]/).filter(Boolean).pop() ?? path;
}

/**
 * The path of a request URL for the sidebar (concept §6.7, unnamed requests show `METHOD path`):
 * scheme and host, or a leading host variable such as `{{host}}`, are left out.
 */
export function requestPath(url: string): string {
  if (url.startsWith('/')) return url;
  const authority = url.replace(/^[^/?#]*:\/\//, '');
  const start = authority.search(/[/?#]/);
  if (start < 0) return '/';
  const rest = authority.slice(start);
  return rest.startsWith('/') ? rest : `/${rest}`;
}
