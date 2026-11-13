// @vitest-environment jsdom
import { render, screen } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import StatusBar from './StatusBar.svelte';

/** What a keyboard user sees: the tooltip after the element took focus. */
function tooltipOf(element: Element): string | undefined {
  element.dispatchEvent(new Event('focus'));
  const text = document.querySelector('[role="tooltip"]')?.textContent ?? undefined;
  element.dispatchEvent(new Event('blur'));
  return text;
}

describe('StatusBar dialect', () => {
  it('names a dialect other than JetBrains next to the format', () => {
    render(StatusBar, { unprotected: [], dialect: 'restClient' });
    const note = screen.getByText('Looks like VS Code REST Client');
    expect(tooltipOf(note)).toContain('IntelliJ, ijhttp and relay');
    expect(note.querySelector('.visually-hidden')?.textContent).toContain('IntelliJ, ijhttp and relay');
  });

  it('names an invalid spec with file and line and opens the settings', async () => {
    let opened = 0;
    const spec = {
      id: 'docs/broken.yaml',
      source: { kind: 'file' as const, path: '/w/docs/broken.yaml', relative: 'docs/broken.yaml' },
      state: 'invalid' as const,
      title: null,
      version: null,
      apiVersion: null,
      operationCount: 0,
      problems: [{ code: 'spec.invalid_syntax', severity: 'error' as const, message: 'expected a value', file: 'docs/broken.yaml', line: 12, column: 5 }],
    };
    render(StatusBar, { unprotected: [], invalidSpecs: [spec], onSpecs: () => opened++ });
    const notice = screen.getByRole('button', { name: /Spec invalid: docs\/broken.yaml:12/ });
    expect(tooltipOf(notice)).toBe('expected a value');
    expect(document.getElementById(notice.getAttribute('aria-describedby') ?? '')?.textContent).toBe('expected a value');
    notice.click();
    expect(opened).toBe(1);
  });

  it('says nothing for JetBrains files', () => {
    render(StatusBar, { unprotected: [], dialect: 'jetBrains' });
    expect(screen.queryByText(/Looks like/)).toBeNull();
  });
});

describe('StatusBar workspace state', () => {
  it('says the folder is in sync, with its place, only while a folder is open', () => {
    const { unmount } = render(StatusBar, { unprotected: [], workspaceRoot: '/Users/me/Sites/bookshelf' });
    expect(document.querySelector('.sync')?.textContent?.replace(/\s+/g, ' ').trim()).toBe('In sync · Sites/bookshelf');
    unmount();
    render(StatusBar, { unprotected: [] });
    expect(document.querySelector('.sync')).toBeNull();
  });

  it('says whether the open file is saved', () => {
    const { unmount } = render(StatusBar, { unprotected: [], save: 'saved' });
    expect(document.querySelector('.save')?.textContent).toBe('Saved');
    unmount();
    const unsaved = render(StatusBar, { unprotected: [], save: 'unsaved' });
    expect(document.querySelector('.save')?.textContent).toBe('Unsaved changes');
    expect(document.querySelector('.save')?.classList.contains('unsaved')).toBe(true);
    unsaved.unmount();
    render(StatusBar, { unprotected: [] });
    expect(document.querySelector('.save')).toBeNull();
  });

  it('names the encoding and, on the right, the environment with its tone', () => {
    render(StatusBar, { unprotected: [], environment: { name: 'production', production: true }, cursor: { line: 5, column: 12 } });
    expect(document.querySelector('.encoding')?.textContent).toBe('UTF-8');
    const env = document.querySelector('.environment');
    expect(env?.textContent?.trim()).toBe('production');
    expect(env?.getAttribute('data-tone')).toBe('risk');
    const cursor = document.querySelector('.cursor') as Element;
    expect((env as Element).compareDocumentPosition(cursor) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    expect(document.querySelector('.right')?.contains(env as Node)).toBe(true);
  });
});

