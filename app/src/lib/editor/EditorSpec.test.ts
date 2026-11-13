// @vitest-environment jsdom
import { CompletionContext } from '@codemirror/autocomplete';
import { EditorView } from '@codemirror/view';
import { fireEvent, render } from '@testing-library/svelte';
import { tick } from 'svelte';
import { describe, expect, it, vi } from 'vitest';
import type { FileOutline, OperationDocs, RequestSpecMatch, SpecEndpoint } from '../ipc/contract';
import { MOCK_ROOT } from '../ipc/mock-data';
import { mockSpecs } from '../ipc/mock-spec-data';
import type { EditorProps, EditorSpec } from '../views';
import Editor from './Editor.svelte';
import { setResultChips } from './requestBlocks';
import { lineContext, specCompletionSource } from './specCompletion';

Range.prototype.getClientRects = () => ({ length: 0, item: () => null, [Symbol.iterator]: [][Symbol.iterator] }) as unknown as DOMRectList;
Range.prototype.getBoundingClientRect = () => new DOMRect();

const text = [
  '### Log in',
  'POST {{host}}/auth/login',
  'Content-Type: application/json',
  '',
  '{',
  '  "user": "reader",',
  '  "re',
  '',
  '### Books',
  'GET {{host}}/catalog/books?sort=',
  '',
  '### Session',
  'POST {{host}}/session',
  '',
  '### Mirror',
  'GET http://localhost:9/unreachable',
].join('\n');
const starts = ['### Log in', '### Books', '### Session', '### Mirror'].map((head) => text.indexOf(head));
const ends = [...starts.slice(1).map((start) => start - 1), text.length];

const outline: FileOutline = {
  path: '/a.http',
  dialect: 'jetBrains',
  requestCount: 4,
  diagnosticCount: 0,
  requests: ['Log in', 'Books', 'Session', 'Mirror'].map((name, index) => ({
    index: index + 1,
    key: name,
    name,
    method: 'GET',
    url: '',
    line: [2, 10, 13, 16][index],
    span: { start: starts[index], end: ends[index] },
    status: 'complete',
  })),
  diagnostics: [],
};

const operations = mockSpecs(MOCK_ROOT).flatMap((spec) => spec.operations);
const endpoints: SpecEndpoint[] = operations.map(({ specId, method, path, summary, operationId, deprecated }) => ({ specId, method, path, summary, operationId, deprecated }));
const find = (method: string, path: string, specId = 'api/openapi.yaml') => endpoints.find((e) => e.method === method && e.path === path && e.specId === specId)!;
const docs = async (ref: { specId: string; method: string; path: string }): Promise<OperationDocs | null> =>
  operations.find((op) => op.specId === ref.specId && op.method === ref.method && op.path === ref.path) ?? null;

const matches: RequestSpecMatch[] = [
  { index: 1, key: 'Log in', kind: 'matched', operation: find('POST', '/auth/login'), chosen: false, candidates: [] },
  { index: 2, key: 'Books', kind: 'matched', operation: find('GET', '/catalog/books'), chosen: false, candidates: [] },
  { index: 3, key: 'Session', kind: 'ambiguous', candidates: [find('POST', '/session'), find('POST', '/session', 'legacy/swagger.json')] },
  { index: 4, key: 'Mirror', kind: 'notInSpec', methods: [] },
];

function setup(props: Partial<EditorProps> = {}) {
  const spec: EditorSpec = { matches, endpoints, docs, onShowDocs: vi.fn(), onChoose: vi.fn() };
  const result = render(Editor, { path: '/a.http', text, outline, readOnly: false, onChange: vi.fn(), onSend: vi.fn(), spec, ...props });
  const view = EditorView.findFromDOM(result.container.querySelector<HTMLElement>('.cm-editor')!)!;
  return { ...result, view, spec };
}

async function complete(view: EditorView, pos: number) {
  const result = await specCompletionSource(new CompletionContext(view.state, pos, true));
  return result && { from: result.from, labels: result.options.map((option) => option.label), options: result.options };
}

describe('Editor spec headers', () => {
  it('shows the matched operation, a chooser for ambiguous matches and a muted "not in spec"', async () => {
    const { container, spec } = setup();
    const matched = [...container.querySelectorAll<HTMLButtonElement>('button.rl-spec-matched')].map((b) => b.textContent);
    expect(matched).toEqual(['POST /auth/login · Log in', 'GET /catalog/books · List books']);
    const chooser = container.querySelector<HTMLSelectElement>('select.rl-spec-ambiguous');
    expect(chooser?.getAttribute('aria-label')).toBe('Choose the operation this request belongs to');
    expect([...(chooser?.options ?? [])].map((o) => o.text)).toEqual([
      '2 operations match, choose one',
      'POST /session · Start a session (api/openapi.yaml)',
      'POST /session · Open a session (legacy/swagger.json)',
    ]);
    expect(container.querySelector('.rl-spec-none')?.textContent).toBe('not in spec');

    await fireEvent.click(container.querySelector<HTMLButtonElement>('button.rl-spec-matched')!);
    expect(spec.onShowDocs).toHaveBeenCalledWith(1);
    chooser!.value = chooser!.options[2].value;
    await fireEvent.change(chooser!);
    expect(spec.onChoose).toHaveBeenCalledWith(3, { specId: 'legacy/swagger.json', method: 'POST', path: '/session' });
  });

  it('keeps the header to one line each: the chips next to the title, the route next to the request line', () => {
    const { container } = setup();
    const lineOf = (element: Element | null) => element?.closest('.cm-line')?.textContent ?? '';
    const chips = [...container.querySelectorAll('.rl-head')];
    const routes = [...container.querySelectorAll('.rl-route')];
    expect(chips.map((chip) => lineOf(chip).startsWith('###'))).toEqual([true, true, true, true]);
    expect(chips.map((chip) => chip.getAttribute('data-tier'))).toEqual(['full', 'full', 'full', 'full']);
    expect(chips.some((chip) => chip.querySelector('.rl-spec'))).toBe(false);
    expect(routes.map((route) => /^(POST|GET) /.test(lineOf(route)))).toEqual([true, true, true, true]);
    expect(container.querySelector('.rl-send-line')).toBeNull();
  });

  it('puts the route on the request line and shortens the chips next to a long title', () => {
    const title = '### Check that the API is reachable';
    const longText = `${title}\nGET {{host}}/health\n`;
    const longOutline: FileOutline = {
      path: '/a.http',
      dialect: 'jetBrains',
      requestCount: 1,
      diagnosticCount: 0,
      requests: [{ index: 1, key: 'Check', name: 'Check', method: 'GET', url: '', line: 2, span: { start: 0, end: longText.length }, status: 'complete' }],
      diagnostics: [],
    };
    const longMatches: RequestSpecMatch[] = [{ index: 1, key: 'Check', kind: 'matched', operation: find('GET', '/health'), chosen: false, candidates: [] }];
    const { container } = setup({ text: longText, outline: longOutline, spec: { matches: longMatches, endpoints, docs, onShowDocs: vi.fn(), onChoose: vi.fn() } });
    const lines = [...container.querySelectorAll('.cm-line')];
    const head = container.querySelector('.rl-head');
    const route = container.querySelector('.rl-route');
    expect(head?.closest('.cm-line')).toBe(lines[0]);
    expect(head?.getAttribute('data-tier')).toBe('compact');
    expect(head?.querySelector('.rl-spec')).toBeNull();
    expect(route?.closest('.cm-line')).toBe(lines[1]);
    expect(route?.textContent).toBe('GET /health · Health check');
  });

  it('lets the route and the chips share the request line, the chips on the right and the route giving way', () => {
    const request = 'GET {{host}}/health';
    const shortText = `${request}\n`;
    const shortOutline: FileOutline = {
      path: '/a.http',
      dialect: 'jetBrains',
      requestCount: 1,
      diagnosticCount: 0,
      requests: [{ index: 1, key: '#1', name: null, method: 'GET', url: '', line: 1, span: { start: 0, end: shortText.length }, status: 'complete' }],
      diagnostics: [],
    };
    const matches1: RequestSpecMatch[] = [{ index: 1, key: '#1', kind: 'matched', operation: find('GET', '/health'), chosen: false, candidates: [] }];
    const { container } = setup({ text: shortText, outline: shortOutline, spec: { matches: matches1, endpoints, docs, onShowDocs: vi.fn(), onChoose: vi.fn() } });
    const line = container.querySelector('.cm-line');
    const parts = [...(line?.querySelectorAll('.rl-head, .rl-route') ?? [])].map((part) => part.className);
    expect(parts).toEqual(['rl-head', 'rl-route']);
    expect(container.querySelector<HTMLElement>('.rl-route')?.style.getPropertyValue('--rl-shared')).toBe('18rem');
  });

  it('names the last result as an image with its full sentence, so the shortened chip loses nothing for assistive tech', () => {
    const { container, view } = setup();
    view.dispatch({ effects: setResultChips.of(new Map([[1, { tone: 'ok' as const, text: '200 · 68 ms · 1/1', label: 'Status 200, 68 ms, 1 of 1 checks passed' }]])) });
    const chip = container.querySelector('.rl-result');
    expect(chip?.getAttribute('role')).toBe('img');
    expect(chip?.getAttribute('aria-label')).toBe('Status 200, 68 ms, 1 of 1 checks passed');
    expect(chip?.textContent).toBe('200 · 68 ms · 1/1');
  });

  it('keeps the plain chip without specs', () => {
    const { container } = setup({ spec: null });
    expect(container.querySelector('.rl-spec')).toBeNull();
    expect(container.querySelectorAll('button.rl-send')).toHaveLength(4);
  });

  it('appends the text of "create request" once per sequence number', async () => {
    const { view, rerender } = setup();
    await rerender({ insert: { text: '### Health check\nGET {{host}}/health\n', seq: 1 } });
    await tick();
    expect(view.state.doc.toString().endsWith('/unreachable\n\n### Health check\nGET {{host}}/health\n')).toBe(true);
    expect(view.state.doc.lineAt(view.state.selection.main.head).text).toBe('GET {{host}}/health');
    // The shell feeds the edited text back, as the tab store does after onChange.
    await rerender({ text: view.state.doc.toString(), insert: { text: '### Health check\nGET {{host}}/health\n', seq: 1 } });
    expect(view.state.doc.toString().split('### Health check')).toHaveLength(2);
  });
});

describe('spec completion', () => {
  it('reads the request line: method, path or query', () => {
    expect(lineContext('PO')).toEqual({ kind: 'method', from: 0 });
    expect(lineContext('GET {{host}}/cat')).toEqual({ kind: 'path', method: 'GET', from: 12 });
    expect(lineContext('GET https://x.example/cat')).toEqual({ kind: 'path', method: 'GET', from: 21 });
    expect(lineContext('GET {{host}}/b?limit=2&so')).toEqual({ kind: 'query', method: 'GET', url: '{{host}}/b?limit=2&so', from: 23, name: null });
    expect(lineContext('GET /b?sort=ti')).toMatchObject({ kind: 'query', from: 12, name: 'sort' });
    expect(lineContext('Content-Type: x')).toBeNull();
  });

  it('completes endpoints with the base URL of the file, and paths of the typed method', async () => {
    const { view } = setup();
    view.dispatch({ changes: { from: text.length, insert: '\n\n###\nGE' } });
    const end = view.state.doc.length;
    const methods = await complete(view, end);
    expect(methods?.labels).toContain('GET /catalog/books');
    expect(methods?.options.find((o) => o.label === 'GET /catalog/books/{id}')?.apply).toBe('GET {{host}}/catalog/books/{{id}}');

    view.dispatch({ changes: { from: end, insert: 'T {{host}}/cat' } });
    const paths = await complete(view, view.state.doc.length);
    expect(paths?.from).toBe(view.state.doc.length - 4);
    expect(paths?.labels).toContain('/catalog/books');
    expect(paths?.labels).not.toContain('/auth/login');
  });

  it('completes query parameters and their enum values from the matched operation', async () => {
    const { view } = setup();
    const value = await complete(view, text.indexOf('sort=') + 5);
    expect(value?.labels).toEqual(['title', 'author', 'year']);
    view.dispatch({ changes: { from: text.indexOf('sort='), to: text.indexOf('sort=') + 5, insert: '' } });
    const names = await complete(view, text.indexOf('?') + 1);
    expect(names?.labels).toEqual(['limit', 'sort', 'genre']);
    expect(names?.options[0].apply).toBe('limit=');
  });

  it('completes body keys of a block typed after the last outline', async () => {
    const { view } = setup();
    view.dispatch({ changes: { from: text.length, insert: '\n\n### New shelf\nPOST {{host}}/shelves\nContent-Type: application/json\n\n{\n  "' } });
    const keys = await complete(view, view.state.doc.length);
    expect(keys?.labels).toEqual(['name', 'visibility']);
  });

  it('completes JSON body keys that are not there yet', async () => {
    const { view } = setup();
    const keys = await complete(view, text.lastIndexOf('"re') + 3);
    expect(keys?.from).toBe(text.lastIndexOf('"re') + 1);
    expect(keys?.labels).toEqual(['password', 'remember']);
    expect(keys?.options[0].apply).toBe('password": ');
    expect(keys?.options[0].detail).toBe('string (password) · required');
  });
});
