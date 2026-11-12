// @vitest-environment jsdom
import { EditorState } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { http } from '@relay/lang-http';
import { afterEach, describe, expect, it } from 'vitest';
import { methodColors } from './methods';

let view: EditorView | null = null;

afterEach(() => view?.destroy());

describe('methodColors', () => {
  it('marks each request method with its colour key', () => {
    const doc = ['GET /a', '', '###', 'POST /b', '', '###', 'DELETE /c', '', '###', 'OPTIONS /d'].join('\n');
    view = new EditorView({ state: EditorState.create({ doc, extensions: [http(), methodColors()] }), parent: document.body });

    const marked = [...view.contentDOM.querySelectorAll('[data-method]')].map((node) => [node.textContent, node.getAttribute('data-method')]);
    expect(marked).toEqual([
      ['GET', 'get'],
      ['POST', 'post'],
      ['DELETE', 'delete'],
      ['OPTIONS', 'other'],
    ]);
  });
});
