// @vitest-environment jsdom
import { json } from '@codemirror/lang-json';
import { ensureSyntaxTree } from '@codemirror/language';
import { EditorState } from '@codemirror/state';
import { EditorView, runScopeHandlers } from '@codemirror/view';
import { render } from '@testing-library/svelte';
import { describe, expect, it } from 'vitest';
import { MOCK_ROOT } from '../ipc/mock-data';
import { mockSpecs } from '../ipc/mock-spec-data';
import { fieldAt } from '../spec/schema';
import { bodySchema, describeField, keyAt, type BodySchema } from './bodyHover';
import CodeView from './CodeView.svelte';

Range.prototype.getClientRects = () => ({ length: 0, item: () => null, [Symbol.iterator]: [][Symbol.iterator] }) as unknown as DOMRectList;
Range.prototype.getBoundingClientRect = () => new DOMRect();

const listBooks = mockSpecs(MOCK_ROOT)[0].operations.find((op) => op.path === '/catalog/books')!;
const media = listBooks.responses[0].content[0];
const documented: BodySchema = { schema: media.schema!, name: media.schemaName, status: '200' };

const body = JSON.stringify(
  { items: [{ id: 1, title: 'A' }, { id: 2, title: 'B', isbn: 'x', genre: 'poetry' }], total: 2, nextCursor: 'c' },
  null,
  2,
);

function state(): EditorState {
  const created = EditorState.create({ doc: body, extensions: [json(), bodySchema.of(documented)] });
  ensureSyntaxTree(created, created.doc.length, 1000);
  return created;
}

describe('body hover', () => {
  it('finds the key path under the pointer, with array indices', () => {
    const at = body.indexOf('"genre"') + 2;
    expect(keyAt(state(), at, false)).toEqual({ path: ['items', 1, 'genre'], from: at - 2, to: at + 5 });
    expect(keyAt(state(), body.indexOf('"poetry"') + 2, false)).toBeNull();
    expect(keyAt(state(), body.indexOf('"poetry"') + 2, true)?.path).toEqual(['items', 1, 'genre']);
  });

  it('describes a documented field and an undocumented key', () => {
    const genre = fieldAt(documented.schema, documented.schema, ['items', 1, 'genre'])!;
    expect(describeField(genre, documented)).toEqual({
      title: 'genre',
      lines: ['string · optional', 'Catalog section.', 'Values: fiction, poetry, history, science', 'Book, response 200'],
    });
    const isbn = fieldAt(documented.schema, documented.schema, ['items', 1, 'isbn'])!;
    expect(describeField(isbn, documented)).toEqual({ title: 'isbn', lines: ['Not in the schema', 'Book, response 200'] });
  });

  it('marks undocumented keys with a dotted underline and a title, and explains the key at the cursor with ⌘I', async () => {
    const { container } = render(CodeView, { text: body, language: 'json', schema: documented });
    const view = EditorView.findFromDOM(container.querySelector<HTMLElement>('.cm-editor')!)!;
    ensureSyntaxTree(view.state, view.state.doc.length, 1000);
    view.dispatch({});
    const marked = [...container.querySelectorAll('.rl-undocumented')].map((mark) => [mark.textContent, mark.getAttribute('title')]);
    expect(marked).toEqual([
      ['"isbn"', 'Not in the schema'],
      ['"nextCursor"', 'Not in the schema'],
    ]);
    view.dispatch({ selection: { anchor: body.indexOf('"total"') + 3 } });
    const handled = runScopeHandlers(view, new KeyboardEvent('keydown', { key: 'i', ctrlKey: true }), 'editor');
    expect(handled).toBe(true);
    expect(container.querySelector('.rl-field')?.textContent).toBe('totalinteger · requiredNumber of books matching the query.BookList, response 200');
    expect(container.querySelector('.cm-announced')?.textContent).toContain('total. integer · required');
  });

  it('closes the field with ⎋ also when focus is outside the body', async () => {
    const { container } = render(CodeView, { text: body, language: 'json', schema: documented });
    const view = EditorView.findFromDOM(container.querySelector<HTMLElement>('.cm-editor')!)!;
    ensureSyntaxTree(view.state, view.state.doc.length, 1000);
    view.dispatch({ selection: { anchor: body.indexOf('"total"') + 3 } });
    runScopeHandlers(view, new KeyboardEvent('keydown', { key: 'i', ctrlKey: true }), 'editor');
    expect(container.querySelector('.rl-field')).not.toBeNull();

    const escape = new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true });
    document.body.dispatchEvent(escape);

    expect(escape.defaultPrevented).toBe(true);
    expect(container.querySelector('.rl-field')).toBeNull();
  });
});
