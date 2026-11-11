// @vitest-environment jsdom
import { forEachDiagnostic } from '@codemirror/lint';
import { EditorView } from '@codemirror/view';
import { fireEvent, render } from '@testing-library/svelte';
import { tick } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import type { FileOutline } from '../ipc/contract';
import Editor from './Editor.svelte';
import { sendUnderCursor } from './requestBlocks';

const text = ['@host = example.test', '', '### Login', 'POST {{host}}/login', '', '### Me', 'GET {{host}}/me'].join('\n');
const login = text.indexOf('### Login');
const me = text.indexOf('### Me');

const outline: FileOutline = {
  path: '/a.http',
  requestCount: 2,
  diagnosticCount: 1,
  requests: [
    { index: 0, key: 'Login', name: 'Login', method: 'POST', url: '/login', line: 4, span: { start: login, end: me - 1 }, status: 'complete' },
    { index: 1, key: 'Me', name: 'Me', method: 'GET', url: '/me', line: 7, span: { start: me, end: text.length }, status: 'complete' },
  ],
  diagnostics: [
    { kind: 'unknownVariable', message: 'host is not defined', line: 7, span: { start: text.lastIndexOf('{{'), end: text.lastIndexOf('}}') + 2 }, severity: 'error' },
  ],
};

function setup(props: Partial<{ text: string; readOnly: boolean }> = {}) {
  const onSend = vi.fn();
  const onChange = vi.fn();
  const onActiveRequest = vi.fn();
  const result = render(Editor, {
    path: '/a.http',
    text,
    outline,
    readOnly: false,
    onChange,
    onSend,
    onActiveRequest,
    ...props,
  });
  const dom = result.container.querySelector<HTMLElement>('.cm-editor');
  const view = dom && EditorView.findFromDOM(dom);
  if (!view) throw new Error('no editor view');
  return { ...result, view, onSend, onChange, onActiveRequest };
}

describe('Editor', () => {
  it('sends the request under the cursor with ⌘↵', () => {
    const { view, onSend, onActiveRequest } = setup();
    view.dispatch({ selection: { anchor: me + 10 } });
    expect(onActiveRequest).toHaveBeenLastCalledWith(1);
    expect(sendUnderCursor(view)).toBe(true);
    expect(onSend).toHaveBeenCalledWith(1);
  });

  it('sends nothing outside every request, and still eats the key', () => {
    const { view, onSend, onActiveRequest } = setup();
    view.dispatch({ selection: { anchor: 2 } });
    expect(onActiveRequest).toHaveBeenLastCalledWith(null);
    expect(sendUnderCursor(view)).toBe(true);
    expect(onSend).not.toHaveBeenCalled();
    expect(view.state.doc.toString()).toBe(text);
  });

  it('sends the block of a clicked chip', async () => {
    const { container, onSend } = setup();
    const chips = container.querySelectorAll<HTMLButtonElement>('button.rl-send');
    expect(chips).toHaveLength(2);
    await fireEvent.click(chips[1]);
    expect(onSend).toHaveBeenCalledWith(1);
  });

  it('shows the core diagnostics', () => {
    const { view } = setup();
    const found: { from: number; to: number; severity: string }[] = [];
    forEachDiagnostic(view.state, (d, from, to) => found.push({ from, to, severity: d.severity }));
    expect(found).toEqual([{ from: text.lastIndexOf('{{'), to: text.lastIndexOf('}}') + 2, severity: 'error' }]);
  });

  it('reports typing through onChange', () => {
    const { view, onChange } = setup();
    view.dispatch({ changes: { from: 0, insert: '# x\n' } });
    expect(onChange).toHaveBeenCalledWith(`# x\n${text}`);
  });

  it('replaces external text and keeps the cursor', async () => {
    const { view, rerender, onChange } = setup();
    const cursor = me + 10;
    view.dispatch({ selection: { anchor: cursor } });
    await rerender({ text: text.replace('/login', '/sign-in') });
    await tick();
    expect(view.state.doc.toString()).toBe(text.replace('/login', '/sign-in'));
    expect(view.state.selection.main.head).toBe(cursor + 2);
    expect(onChange).not.toHaveBeenCalled();
  });

  it('is read-only on request', () => {
    const { view } = setup({ readOnly: true });
    expect(view.state.readOnly).toBe(true);
  });
});
