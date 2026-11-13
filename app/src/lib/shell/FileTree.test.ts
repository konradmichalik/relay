// @vitest-environment jsdom
import { fireEvent, render, screen } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import type { FileOutline, HttpFile } from '../ipc/contract';
import FileTree from './FileTree.svelte';

const file = (relative: string): HttpFile => ({ path: `/w/${relative}`, relative, readOnly: false, outsideRoot: false, requestCount: 2, lastRun: 'notRun' });

function setup() {
  return render(FileTree, {
    files: [file('api/auth.http'), file('root.http')],
    outlineFor: () => null,
    glyphFor: () => 'notRun',
    activePath: null,
    activeRequest: null,
    onOpenFile: vi.fn(),
    onOpenRequest: vi.fn(),
    onExpand: vi.fn(),
    root: '/w',
    onTest: vi.fn(),
    onCopy: vi.fn(),
    onSendRequest: vi.fn(),
  });
}

describe('FileTree icons', () => {
  it('shows a folder icon on folders and a file icon on files, as on the Signal boards', () => {
    const { container } = setup();
    const folder = container.querySelector('.row.folder');
    expect(folder?.querySelector('.ico.folder svg')).not.toBeNull();
    const files = container.querySelectorAll('.row.file');
    expect(files).toHaveLength(2);
    for (const row of files) expect(row.querySelector('.ico.file svg')).not.toBeNull();
  });

  it('keeps the icons out of the accessible name of the rows', () => {
    const { container } = setup();
    for (const icon of container.querySelectorAll('.ico svg')) expect(icon.getAttribute('aria-hidden')).toBe('true');
  });
});

const request = (index: number, method: string) => ({
  index,
  key: `r${index}`,
  name: null,
  method,
  url: `/r${index}`,
  line: index,
  span: { start: 0, end: 1 },
  status: 'complete' as const,
});
const outline = (path: string, methods: string[]): FileOutline => ({
  path,
  dialect: 'jetBrains',
  requestCount: methods.length,
  diagnosticCount: 0,
  requests: methods.map((method, index) => request(index + 1, method)),
  diagnostics: [],
});

describe('FileTree method column', () => {
  it('is as wide as the longest method of the file, so a file of GETs is not padded for DELETE', async () => {
    const outlines: Record<string, FileOutline> = {
      '/w/root.http': outline('/w/root.http', ['GET', 'GET']),
      '/w/api/auth.http': outline('/w/api/auth.http', ['GET', 'DELETE']),
    };
    const { container } = render(FileTree, {
      files: [file('api/auth.http'), file('root.http')],
      outlineFor: (path: string) => outlines[path] ?? null,
      glyphFor: () => 'notRun',
      activePath: null,
      activeRequest: null,
      onOpenFile: vi.fn(),
      onOpenRequest: vi.fn(),
      onExpand: vi.fn(),
      root: '/w',
      onTest: vi.fn(),
      onCopy: vi.fn(),
      onSendRequest: vi.fn(),
    });
    for (const toggle of container.querySelectorAll('.toggle[aria-expanded="false"]')) await fireEvent.click(toggle);
    const widths = [...container.querySelectorAll<HTMLElement>('.request')].map((row) => row.style.getPropertyValue('--method-chars'));
    expect(widths.sort()).toEqual(['3', '3', '6', '6']);
  });
});

describe('FileTree context menus', () => {
  function menuSetup() {
    const props = {
      files: [file('api/auth.http')],
      outlineFor: (path: string) => (path === '/w/api/auth.http' ? outline(path, ['GET', 'POST']) : null),
      glyphFor: () => 'notRun' as const,
      activePath: null,
      activeRequest: null,
      onOpenFile: vi.fn(),
      onOpenRequest: vi.fn(),
      onExpand: vi.fn(),
      root: '/w',
      onTest: vi.fn(),
      onCopy: vi.fn(),
      onSendRequest: vi.fn(),
    };
    return { props, ...render(FileTree, props) };
  }
  const items = () => screen.getAllByRole('menuitem').map((item) => item.textContent?.trim());
  const withoutIcon = () => screen.getAllByRole('menuitem').filter((item) => !item.querySelector('svg.icon'));

  it('offers open, test and the two paths on a file, and copies the one that is picked', async () => {
    const { props, container } = menuSetup();
    await fireEvent.contextMenu(container.querySelector('.row.file .open') as Element);
    expect(items()).toEqual(['Open', 'Test', 'Copy path', 'Copy relative path']);
    expect(withoutIcon()).toEqual([]);
    await fireEvent.click(screen.getByRole('menuitem', { name: 'Copy relative path' }));
    expect(props.onCopy).toHaveBeenCalledWith('api/auth.http');
    expect(screen.queryByRole('menu')).toBeNull();
  });

  it('offers test and the paths on a folder, but no open', async () => {
    const { container } = menuSetup();
    await fireEvent.contextMenu(container.querySelector('.row.folder') as Element);
    expect(items()).toEqual(['Test', 'Copy path', 'Copy relative path']);
  });

  it('offers open, send and the URL on a request, and sends the one that was clicked', async () => {
    const { props, container } = menuSetup();
    for (const toggle of container.querySelectorAll('.toggle[aria-expanded="false"]')) await fireEvent.click(toggle);
    const rows = container.querySelectorAll('.row.request');
    await fireEvent.contextMenu(rows[1]);
    expect(items()).toEqual(['Open', 'Send', 'Copy URL']);
    expect(withoutIcon()).toEqual([]);
    await fireEvent.click(screen.getByRole('menuitem', { name: 'Send' }));
    expect(props.onSendRequest).toHaveBeenCalledWith('/w/api/auth.http', 2);
  });
});
