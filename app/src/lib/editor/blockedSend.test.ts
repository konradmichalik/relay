// @vitest-environment jsdom
import { EditorView } from '@codemirror/view';
import { fireEvent, render } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import type { FileOutline } from '../ipc/contract';
import Editor from './Editor.svelte';
import { sendUnderCursor } from './requestBlocks';

Range.prototype.getClientRects = () => ({ length: 0, item: () => null, [Symbol.iterator]: [][Symbol.iterator] }) as unknown as DOMRectList;
Range.prototype.getBoundingClientRect = () => new DOMRect();

const text = ['### Broken', 'POST /login', 'Content-Type json', '', '### Fine', 'GET /me'].join('\n');
const broken = 0;
const fine = text.indexOf('### Fine');
const badHeader = text.indexOf('Content-Type json');

const outline: FileOutline = {
  path: '/a.http',
  dialect: 'jetBrains',
  requestCount: 2,
  diagnosticCount: 1,
  requests: [
    { index: 0, key: 'Broken', name: 'Broken', method: 'POST', url: '/login', line: 2, span: { start: broken, end: fine - 1 }, status: 'incomplete' },
    { index: 1, key: 'Fine', name: 'Fine', method: 'GET', url: '/me', line: 6, span: { start: fine, end: text.length }, status: 'complete' },
  ],
  diagnostics: [
    {
      kind: 'parse.header_missing_colon',
      message: 'header has no colon',
      line: 3,
      span: { start: badHeader, end: badHeader + 'Content-Type json'.length },
      severity: 'error',
    },
  ],
};

function setup() {
  const onSend = vi.fn();
  const result = render(Editor, { path: '/a.http', text, outline, readOnly: false, onChange: vi.fn(), onSend });
  const dom = result.container.querySelector<HTMLElement>('.cm-editor');
  const view = dom && EditorView.findFromDOM(dom);
  if (!view) throw new Error('no editor view');
  return { ...result, view, onSend };
}

describe('send in a block with a syntax error', () => {
  it('renders that block chip disabled with the line to fix, the other one enabled', () => {
    const { container } = setup();
    const [first, second] = container.querySelectorAll<HTMLButtonElement>('button.rl-send');
    expect(first.getAttribute('aria-disabled')).toBe('true');
    expect(first.getAttribute('aria-label')).toBe('Fix the syntax error on line 3 first');
    first.dispatchEvent(new Event('focus'));
    expect(document.querySelector('[role="tooltip"]')?.textContent).toBe('Fix the syntax error on line 3 first');
    first.dispatchEvent(new Event('blur'));
    expect(second.getAttribute('aria-disabled')).toBeNull();
  });

  it('does not send the broken block from the chip, but still sends the complete one', async () => {
    const { container, onSend } = setup();
    const [first, second] = container.querySelectorAll<HTMLButtonElement>('button.rl-send');
    await fireEvent.click(first);
    expect(onSend).not.toHaveBeenCalled();
    await fireEvent.click(second);
    expect(onSend).toHaveBeenCalledWith(1);
  });

  it('moves the cursor to the error on ⌘↵ in the broken block instead of sending', () => {
    const { view, onSend } = setup();
    view.dispatch({ selection: { anchor: 5 } });
    expect(sendUnderCursor(view)).toBe(true);
    expect(onSend).not.toHaveBeenCalled();
    expect(view.state.selection.main.head).toBe(badHeader);
    view.dispatch({ selection: { anchor: fine + 4 } });
    sendUnderCursor(view);
    expect(onSend).toHaveBeenCalledWith(1);
  });
});
