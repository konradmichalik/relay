// @vitest-environment jsdom
import { forEachDiagnostic } from '@codemirror/lint';
import { activateHover, EditorView, runScopeHandlers } from '@codemirror/view';
import { fireEvent, render } from '@testing-library/svelte';
import { tick } from 'svelte';
import { undo } from '@codemirror/commands';
import { describe, expect, it, vi } from 'vitest';
import type { FileOutline, VariableInfo } from '../ipc/contract';
import type { EditorProps } from '../views';
import Editor from './Editor.svelte';
import { sendUnderCursor } from './requestBlocks';

// jsdom has no layout; CodeMirror measures text ranges once a timer lets it.
Range.prototype.getClientRects = () => ({ length: 0, item: () => null, [Symbol.iterator]: [][Symbol.iterator] }) as unknown as DOMRectList;
Range.prototype.getBoundingClientRect = () => new DOMRect();

const text = ['@host = example.test', '', '### Login', 'POST {{host}}/login', '', '### Me', 'GET {{host}}/me'].join('\n');
const login = text.indexOf('### Login');
const me = text.indexOf('### Me');

const outline: FileOutline = {
  path: '/a.http',
  dialect: 'jetBrains',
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

function setup(props: Partial<EditorProps> = {}) {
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

describe('Editor result chips', () => {
  const ok = { tone: 'ok' as const, text: '200 · 184 ms · 2/2', label: 'Last result: status 200, 184 ms, 2 of 2 checks passed' };

  it('shows the latest result of a request in its block header, in front of the Send chip', () => {
    const { container } = setup({ results: new Map([[0, ok]]) });
    const chips = container.querySelectorAll('.rl-result');
    expect(chips).toHaveLength(1);
    expect(chips[0].textContent).toBe('200 · 184 ms · 2/2');
    expect(chips[0].classList.contains('rl-result-ok')).toBe(true);
    expect(chips[0].getAttribute('aria-label')).toBe(ok.label);
    const send = chips[0].parentElement?.querySelector('button.rl-send');
    expect(send).not.toBeNull();
    expect(chips[0].compareDocumentPosition(send as Element) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
  });

  it('shows a failing result in red and nothing for a request without one', () => {
    const { container } = setup({ results: new Map([[1, { ...ok, tone: 'risk' as const, text: '404 · 83 ms' }]]) });
    expect(container.querySelectorAll('.rl-result')).toHaveLength(1);
    expect(container.querySelector('.rl-result')?.classList.contains('rl-result-risk')).toBe(true);
    expect(container.querySelectorAll('button.rl-send')).toHaveLength(2);
  });

  it('follows a result that arrives later', async () => {
    const { container, rerender } = setup();
    expect(container.querySelector('.rl-result')).toBeNull();
    await rerender({ results: new Map([[0, ok]]) } as never);
    await tick();
    expect(container.querySelector('.rl-result')?.textContent).toBe('200 · 184 ms · 2/2');
  });
});

describe('Editor selection', () => {
  it('draws the selection above the active block, whose opaque background would hide it', () => {
    setup();
    const css = [...document.querySelectorAll('style')].map((style) => style.textContent ?? '').join('\n');
    expect(css).toMatch(/\.cm-selectionLayer\s*\{[^}]*z-index:\s*1/);
  });
});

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

  it('explains the chip with a tooltip and has no native title on it', () => {
    const { container } = setup();
    const chip = container.querySelector<HTMLButtonElement>('button.rl-send');
    expect(chip?.hasAttribute('title')).toBe(false);
    chip?.dispatchEvent(new Event('focus'));
    expect(document.querySelector('[role="tooltip"]')?.textContent).toBe('Send this request (⌘↵)');
    chip?.dispatchEvent(new Event('blur'));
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

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: unknown) => void;
  const promise = new Promise<T>((res, rej) => {
    resolve = res;
    reject = rej;
  });
  return { promise, resolve, reject };
}

function info(name: string, value: string | null, extra: Partial<VariableInfo> = {}): VariableInfo {
  return {
    name,
    value,
    masked: false,
    source: { kind: 'inline', file: 'a.http', environment: null, line: 1 },
    overrides: [],
    blockedByTrust: false,
    ...extra,
  };
}

// jsdom is not a Mac, so Mod is Ctrl here.
function press(view: EditorView, key: string, mod = false): boolean {
  return runScopeHandlers(view, new KeyboardEvent('keydown', { key, ctrlKey: mod }), 'editor');
}

async function settle(): Promise<void> {
  await new Promise((resolve) => setTimeout(resolve, 0));
  await tick();
}

function paste(view: EditorView, pasted: string): void {
  const event = new Event('paste', { bubbles: true, cancelable: true });
  Object.defineProperty(event, 'clipboardData', { value: { getData: () => pasted } });
  view.contentDOM.dispatchEvent(event);
}

describe('Editor reveal and cursor', () => {
  it('moves the cursor to the request line and focuses on reveal', async () => {
    const { view, rerender } = setup();
    await rerender({ reveal: { index: 1, seq: 1 } });
    expect(view.state.selection.main.head).toBe(text.indexOf('GET'));
    expect(view.hasFocus).toBe(true);
  });

  it('shows the focus ring after a reveal from the keyboard, not from a click elsewhere', async () => {
    const { container, rerender } = setup();
    const editor = container.querySelector('.editor');
    window.dispatchEvent(new PointerEvent('pointerdown'));
    await rerender({ reveal: { index: 1, seq: 1 } });
    await settle();
    expect(editor?.classList.contains('keyboard')).toBe(false);
    (document.activeElement as HTMLElement | null)?.blur();
    await settle();
    window.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter' }));
    await rerender({ reveal: { index: 0, seq: 2 } });
    await settle();
    expect(editor?.classList.contains('keyboard')).toBe(true);
  });

  it('wraps long lines so the send button stays in view', () => {
    const { container } = setup();
    expect(container.querySelector('.cm-content')?.classList.contains('cm-lineWrapping')).toBe(true);
  });

  it('repeats the same index with a new seq', async () => {
    const { view, rerender } = setup();
    await rerender({ reveal: { index: 0, seq: 1 } });
    view.dispatch({ selection: { anchor: 0 } });
    await rerender({ reveal: { index: 0, seq: 1 } });
    expect(view.state.selection.main.head).toBe(0);
    await rerender({ reveal: { index: 0, seq: 2 } });
    expect(view.state.selection.main.head).toBe(text.indexOf('POST'));
  });

  it('reports 1-based line and column only when they change', () => {
    const onCursor = vi.fn();
    const { view } = setup({ onCursor });
    expect(onCursor).toHaveBeenLastCalledWith(1, 1);
    view.dispatch({ selection: { anchor: me + 4 } });
    expect(onCursor).toHaveBeenLastCalledWith(6, 5);
    const calls = onCursor.mock.calls.length;
    view.dispatch({ effects: [] });
    expect(onCursor).toHaveBeenCalledTimes(calls);
  });
});

describe('Editor variables', () => {
  const host = text.lastIndexOf('{{host}}');

  it('opens the popover with ⌘I and closes it with ⎋', async () => {
    const explainVariable = vi.fn(async () =>
      info('host', 'example.test', {
        overrides: [{ kind: 'publicEnv', file: 'http-client.env.json', environment: 'local', line: 2 }],
      }),
    );
    const { view, container } = setup({ explainVariable });
    view.dispatch({ selection: { anchor: host + 3 } });
    expect(press(view, 'i', true)).toBe(true);
    await settle();
    expect(explainVariable).toHaveBeenCalledWith(host + 2, text);
    const popover = container.querySelector('.rl-variable-popover');
    expect(popover?.textContent).toContain('{{host}}');
    expect(popover?.textContent).toContain('example.test');
    expect(popover?.textContent).toContain('In file · a.http, line 1');
    expect(popover?.textContent).toContain('Env file · http-client.env.json › local, line 2 · overridden');
    // Focus stays in the text, so a screen reader hears the popover through CodeMirror's live region.
    expect(container.querySelector('.cm-announced')?.textContent).toContain('{{host}} example.test');
    expect(press(view, 'Escape')).toBe(true);
    expect(container.querySelector('.rl-variable-popover')).toBeNull();
    expect(press(view, 'Escape')).toBe(false);
  });

  it('passes byte offsets after non-ASCII text', async () => {
    const explainVariable = vi.fn(async () => null);
    const source = `# Grüße 😀
${text}`;
    const { view } = setup({ text: source, outline: null, explainVariable });
    const at = source.lastIndexOf('{{host}}');
    view.dispatch({ selection: { anchor: at + 3 } });
    press(view, 'i', true);
    await settle();
    expect(explainVariable).toHaveBeenCalledWith(new TextEncoder().encode(source.slice(0, at + 2)).length, source);
  });

  it('shows missing and blocked values', async () => {
    const results = [info('host', null, { source: null }), info('host', null, { blockedByTrust: true })];
    const { view, container } = setup({ explainVariable: async () => results.shift() ?? null });
    view.dispatch({ selection: { anchor: host + 3 } });
    press(view, 'i', true);
    await settle();
    expect(container.querySelector('.rl-variable-popover')?.textContent).toContain('missing');
    press(view, 'Escape');
    press(view, 'i', true);
    await settle();
    expect(container.querySelector('.rl-variable-popover')?.textContent).toContain('Blocked until you trust this folder');
  });

  it('shows only the latest of two ⌘I results', async () => {
    const first = deferred<VariableInfo | null>();
    const second = deferred<VariableInfo | null>();
    const pending = [first.promise, second.promise];
    const { view, container } = setup({ explainVariable: () => pending.shift() ?? Promise.resolve(null) });
    view.dispatch({ selection: { anchor: text.indexOf('{{host}}') + 3 } });
    press(view, 'i', true);
    view.dispatch({ selection: { anchor: host + 3 } });
    press(view, 'i', true);
    second.resolve(info('host', 'second'));
    await settle();
    first.resolve(info('host', 'first'));
    await settle();
    const popovers = container.querySelectorAll('.rl-variable-popover');
    expect(popovers).toHaveLength(1);
    expect(popovers[0].textContent).toContain('second');
  });

  it('ignores a stale hover result', async () => {
    const first = deferred<VariableInfo | null>();
    const second = deferred<VariableInfo | null>();
    const pending = [first.promise, second.promise];
    // Without diagnostics, so the lint hover does not update the view (which restarts every hover).
    const { view, container } = setup({
      outline: { ...outline, diagnosticCount: 0, diagnostics: [] },
      explainVariable: () => pending.shift() ?? Promise.resolve(null),
    });
    activateHover(view, text.indexOf('{{host}}') + 3, 1);
    activateHover(view, host + 3, 1);
    first.resolve(info('host', 'first'));
    await settle();
    expect(container.querySelector('.rl-variable-popover')).toBeNull();
    second.resolve(info('host', 'second'));
    await settle();
    expect(container.querySelector('.rl-variable-popover')?.textContent).toContain('second');
  });

  it('shows nothing off a variable or when the core has no answer', async () => {
    const explainVariable = vi.fn(async () => null);
    const { view, container } = setup({ explainVariable });
    view.dispatch({ selection: { anchor: 2 } });
    press(view, 'i', true);
    view.dispatch({ selection: { anchor: host + 3 } });
    press(view, 'i', true);
    await settle();
    expect(explainVariable).toHaveBeenCalledTimes(1);
    expect(container.querySelector('.rl-variable-popover')).toBeNull();
  });
});

describe('Editor cURL paste', () => {
  const curl = 'curl https://example.test/a';
  const converted = '### Imported from curl\nGET https://example.test/a\n';

  it('inserts the converted request as one undoable change', async () => {
    const convertPaste = vi.fn(async () => converted);
    const { view, onChange } = setup({ convertPaste });
    view.dispatch({ selection: { anchor: text.length } });
    paste(view, curl);
    await settle();
    expect(convertPaste).toHaveBeenCalledWith(curl);
    expect(view.state.doc.toString()).toBe(`${text}\n\n${converted}`);
    expect(onChange).toHaveBeenLastCalledWith(`${text}\n\n${converted}`);
    undo(view);
    expect(view.state.doc.toString()).toBe(text);
  });

  it('pastes the original text when conversion returns null or fails', async () => {
    const results = [async () => null, async () => Promise.reject(new Error('usage.invalid_curl'))];
    const { view } = setup({ convertPaste: () => results.shift()?.() ?? Promise.resolve(null) });
    view.dispatch({ selection: { anchor: 0 } });
    paste(view, curl);
    await settle();
    expect(view.state.doc.toString()).toBe(`${curl}${text}`);
    paste(view, 'curl x ');
    await settle();
    expect(view.state.doc.toString()).toBe(`${curl}curl x ${text}`);
  });

  it('leaves other pastes to CodeMirror', () => {
    const convertPaste = vi.fn(async () => converted);
    const { view } = setup({ convertPaste });
    paste(view, 'GET /x');
    expect(convertPaste).not.toHaveBeenCalled();
  });
});
