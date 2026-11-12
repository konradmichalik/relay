// @vitest-environment jsdom
import { json } from '@codemirror/lang-json';
import { EditorState } from '@codemirror/state';
import { render } from '@testing-library/svelte';
import { EditorView } from '@codemirror/view';
import { describe, expect, it } from 'vitest';
import BodyContent from './BodyContent.svelte';
import { pointerRange } from './deviations';

const BODY = JSON.stringify({ user: { name: 'Ada', 'a/b': 1, groups: ['x', { id: 'y' }] }, total: '3' }, null, 2);

function state(doc: string): EditorState {
  return EditorState.create({ doc, extensions: [json()] });
}

const slice = (doc: string, range: { from: number; to: number } | null) => (range ? doc.slice(range.from, range.to) : null);

describe('pointerRange', () => {
  it('finds the key of a property, escaped segments included', () => {
    const s = state(BODY);
    expect(slice(BODY, pointerRange(s, '/total'))).toBe('"total"');
    expect(slice(BODY, pointerRange(s, '/user/name'))).toBe('"name"');
    expect(slice(BODY, pointerRange(s, '/user/a~1b'))).toBe('"a/b"');
  });

  it('finds array elements by index and stops at the first line of a container', () => {
    const s = state(BODY);
    expect(slice(BODY, pointerRange(s, '/user/groups/0'))).toBe('"x"');
    expect(slice(BODY, pointerRange(s, '/user/groups/1'))).toBe('{');
    expect(slice(BODY, pointerRange(s, '/user/groups/1/id'))).toBe('"id"');
  });

  it('marks the start of the body for the empty pointer and the parent of a missing field', () => {
    const s = state(BODY);
    expect(slice(BODY, pointerRange(s, ''))).toBe('{');
    expect(slice(BODY, pointerRange(s, '/nope'))).toBe('{');
    expect(slice(BODY, pointerRange(s, '/user/title'))).toBe('"user"');
    expect(slice(BODY, pointerRange(s, '/user/groups/7'))).toBe('"groups"');
    expect(pointerRange(s, '/user/nope/x')).toBeNull();
  });
});

describe('deviations in the body view', () => {
  const deviations = [{ pointer: '/total', message: 'total: expected integer, got string "3"' }];

  it('underlines deviating fields with the message as title', () => {
    const { container } = render(BodyContent, {
      bytes: new TextEncoder().encode(JSON.stringify({ total: '3', ok: true })),
      kind: 'json',
      view: 'json',
      contentType: 'application/json',
      onView: () => {},
      deviations,
    });

    const mark = container.querySelector('.rl-deviation');
    expect(mark?.textContent).toBe('"total"');
    expect(mark?.getAttribute('title')).toBe('total: expected integer, got string "3"');
  });

  it('selects the field it is asked to reveal', async () => {
    const body = JSON.stringify({ ok: true, total: '3' });
    const { container, rerender } = render(BodyContent, {
      bytes: new TextEncoder().encode(body),
      kind: 'json',
      view: 'json',
      contentType: 'application/json',
      onView: () => {},
      deviations,
      reveal: null,
    });
    await rerender({ reveal: { pointer: '/total', seq: 1 } });

    const view = EditorView.findFromDOM(container.querySelector<HTMLElement>('.cm-editor')!)!;
    const { from, to } = view.state.selection.main;
    expect(view.state.sliceDoc(from, to)).toBe('"total"');
  });
});
