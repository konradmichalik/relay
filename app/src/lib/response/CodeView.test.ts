// @vitest-environment jsdom
import { EditorView } from '@codemirror/view';
import { render } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import BodyContent from './BodyContent.svelte';
import { CODE_VIEW_LIMIT } from './format';

const encode = (text: string): Uint8Array => new TextEncoder().encode(text);

function renderBody(body: string, view: 'json' | 'text' = 'json') {
  return render(BodyContent, { bytes: encode(body), kind: view === 'json' ? 'json' : 'text', view, contentType: null, onView: () => {} });
}

describe('response body code view', () => {
  it('shows pretty JSON with readable escapes in a labelled, read-only view', () => {
    const { container } = renderBody('{"name":"M\\u00fcller","list":[1,2]}');
    const content = container.querySelector('.cm-content');

    expect(content?.getAttribute('aria-label')).toBe('Response body');
    expect(content?.getAttribute('aria-readonly')).toBe('true');
    expect(container.querySelector('.cm-content')?.textContent).toContain('"name": "Müller"');
  });

  it('offers folding for JSON but not for plain text', () => {
    expect(renderBody('{"a":{"b":1}}').container.querySelector('.cm-foldGutter')).not.toBeNull();
    expect(renderBody('plain', 'text').container.querySelector('.cm-foldGutter')).toBeNull();
  });

  it('opens its own search with ⌘F, inside the body view', () => {
    const { container } = renderBody('{"a":1}');
    const content = container.querySelector<HTMLElement>('.cm-content')!;
    // jsdom is not a Mac for CodeMirror, so Mod-f is Ctrl-f here.
    content.dispatchEvent(new KeyboardEvent('keydown', { key: 'f', ctrlKey: true, bubbles: true }));

    expect(container.querySelector('.cm-search')).not.toBeNull();
  });

  it('says when only the start of a large body is shown', () => {
    const { container } = renderBody('x'.repeat(CODE_VIEW_LIMIT + 10), 'text');

    expect(container.querySelector('.notice')?.textContent).toMatch(/2\.0 MB/);
    const view = EditorView.findFromDOM(container.querySelector<HTMLElement>('.cm-editor')!);
    expect(view?.state.doc.length).toBe(CODE_VIEW_LIMIT);
  });
});
