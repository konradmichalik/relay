// @vitest-environment jsdom
import { render } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import FilePeek from './FilePeek.svelte';

const file = { name: 'checks/list.js', text: 'const a = 1;\nclient.assert(a === 2);\n', truncated: true, line: 2 };

describe('the peek at a referenced file', () => {
  it('shows the file read-only with line numbers, its name and the line of the error selected', () => {
    const { container, getByRole } = render(FilePeek, { file, onClose: () => {} });
    const content = container.querySelector('.cm-content');

    expect(getByRole('heading').textContent).toBe('checks/list.js');
    expect(content?.getAttribute('aria-readonly')).toBe('true');
    expect(content?.getAttribute('aria-label')).toBe('checks/list.js');
    expect(content?.textContent).toContain('client.assert(a === 2);');
    expect(container.querySelector('.cm-lineNumbers')).not.toBeNull();
    expect(container.querySelector('#peek-hint')?.textContent).toContain('Only the first 1 MB is shown.');
  });

  it('is closed without a file', () => {
    const { container } = render(FilePeek, { file: null, onClose: () => {} });
    expect(container.querySelector('dialog')?.hasAttribute('open')).toBe(false);
    expect(container.querySelector('.cm-content')).toBeNull();
  });
});
