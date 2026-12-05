// @vitest-environment jsdom
import { EditorState } from '@codemirror/state';
import { EditorView, runScopeHandlers } from '@codemirror/view';
import { http } from '@relay/lang-http';
import { describe, expect, it } from 'vitest';
import { filePeek, fileReferenceAt, fileReferenceOpener } from './filePeek';
import { variableExplainer, variablePopover } from './variablePopover';

const DOC = [
  '### List books',
  '< ./prepare.js',
  'POST {{host}}/books',
  'Content-Type: application/json',
  '',
  '< ./bodies/book.json',
  '',
  '> checks/list.js',
  '',
  '>> out/books.json',
  '',
  '### By variable',
  'GET {{host}}/books',
  '',
  '> {{checks}}/list.js',
  '',
  '### Inline',
  'GET {{host}}/books',
  '',
  '> {% client.log("./not-a-file.js"); %}',
].join('\n');

const state = EditorState.create({ doc: DOC, extensions: [http()] });
const at = (text: string): number => DOC.indexOf(text) + 3;

describe('fileReferenceAt', () => {
  it('finds the path of a response handler, a pre-request handler and a body file', () => {
    for (const path of ['checks/list.js', './prepare.js', './bodies/book.json']) {
      const from = DOC.indexOf(path);
      expect(fileReferenceAt(state, at(path))).toEqual({ from, to: from + path.length, path });
    }
  });

  it('counts the cursor at either end of the path, as ⌘I needs', () => {
    const from = DOC.indexOf('checks/list.js');
    expect(fileReferenceAt(state, from)?.path).toBe('checks/list.js');
    expect(fileReferenceAt(state, from + 'checks/list.js'.length)?.path).toBe('checks/list.js');
  });

  it('leaves out what relay writes, what depends on variables and what is not a path', () => {
    expect(fileReferenceAt(state, at('out/books.json'))).toBeNull();
    expect(fileReferenceAt(state, at('{{checks}}/list.js') + 12)).toBeNull();
    expect(fileReferenceAt(state, at('./not-a-file.js'))).toBeNull();
    expect(fileReferenceAt(state, at('POST'))).toBeNull();
  });
});

describe('⌘I on a file path', () => {
  function editor(cursor: number, opened: string[], explained: number[]): EditorView {
    return new EditorView({
      parent: document.body,
      state: EditorState.create({
        doc: DOC,
        selection: { anchor: cursor },
        extensions: [
          http(),
          filePeek(),
          fileReferenceOpener.of((path) => opened.push(path)),
          variablePopover(),
          variableExplainer.of(async (offset) => {
            explained.push(offset);
            return null;
          }),
        ],
      }),
    });
  }
  const press = (view: EditorView): boolean =>
    runScopeHandlers(view, new KeyboardEvent('keydown', { key: 'i', ctrlKey: true }), 'editor');

  it('shows the file and leaves variables to the variable popover', () => {
    const opened: string[] = [];
    const explained: number[] = [];

    expect(press(editor(at('checks/list.js'), opened, explained))).toBe(true);
    expect(opened).toEqual(['checks/list.js']);
    expect(explained).toEqual([]);

    press(editor(DOC.indexOf('{{host}}') + 3, opened, explained));
    expect(opened).toEqual(['checks/list.js']);
    expect(explained).toHaveLength(1);
  });
});
