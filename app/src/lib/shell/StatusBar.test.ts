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
