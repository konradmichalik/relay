// @vitest-environment jsdom
import { render } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import type { HttpFile } from '../ipc/contract';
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
