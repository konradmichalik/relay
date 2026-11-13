// @vitest-environment jsdom
import { fireEvent, render, screen, within } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import type { OperationDocs, RequestSpecMatch, SpecEndpoint } from '../ipc/contract';
import { MOCK_ROOT } from '../ipc/mock-data';
import { mockSpecs } from '../ipc/mock-spec-data';
import type { ResponseState, SpecView } from '../views';
import ResponsePanel from './ResponsePanel.svelte';

const operations = mockSpecs(MOCK_ROOT).flatMap((spec) => spec.operations);
const op = (method: string, path: string, specId = 'api/openapi.yaml') =>
  operations.find((candidate) => candidate.method === method && candidate.path === path && candidate.specId === specId)!;
const endpoint = ({ specId, method, path, summary, operationId, deprecated }: OperationDocs): SpecEndpoint => ({ specId, method, path, summary, operationId, deprecated });

function spec(match: RequestSpecMatch, docs: OperationDocs | null, onChoose = vi.fn()): SpecView {
  return { match, docs, bodyDocs: docs, docsRequest: 0, onChoose };
}

function renderPanel(state: ResponseState, view: SpecView | null) {
  return render(ResponsePanel, {
    state,
    history: null,
    position: null,
    onNavigate: vi.fn(),
    onCancel: vi.fn(),
    historyBodyUrl: () => '',
    onSaveBody: vi.fn(),
    spec: view,
  });
}

const login = op('POST', '/auth/login');
const matched: RequestSpecMatch = { index: 2, key: 'Login', kind: 'matched', operation: endpoint(login), chosen: false, candidates: [] };

function loginResponse(): ResponseState {
  const state: ResponseState = {
    kind: 'done',
    method: 'POST',
    url: 'http://localhost:8787/auth/login',
    response: {
      status: 200,
      durationMs: 10,
      sizeBytes: 2,
      timings: { dnsMs: null, connectMs: null, tlsMs: null, firstByteMs: null, downloadMs: null, totalMs: 10 },
      headers: [['content-type', 'application/json']],
      redirects: [],
    },
    bodyUrl: `data:application/json;base64,${btoa('{"token":"t"}')}`,
    bodySource: null,
    result: { id: 'auth.http#Login', file: 'auth.http', line: 1, name: 'Login', request: null, response: null, checks: [], globalsSet: [], warnings: [], error: null },
  };
  return state;
}

describe('Docs tab', () => {
  it('explains the matched operation before anything was sent', () => {
    renderPanel({ kind: 'idle' }, spec(matched, login));
    const docs = screen.getByRole('region', { name: 'Docs from the API spec' });
    expect(within(docs).getByRole('heading', { level: 3 }).textContent).toBe('POST /auth/login');
    expect(within(docs).getByText('Log in')).toBeTruthy();
    expect(within(docs).getByText('api/openapi.yaml:27')).toBeTruthy();
    expect(within(docs).getByText(/Exchanges reader credentials/)).toBeTruthy();
    expect(within(docs).getByRole('heading', { name: /Request body/ }).textContent).toContain('required');
    expect(within(docs).getAllByText('password').length).toBeGreaterThan(0);
    const responses = within(docs).getAllByRole('group');
    expect(responses.map((group) => group.querySelector('summary')?.textContent?.trim().split(' ')[0])).toContain('401');
  });

  it('adds a Docs tab next to Body, Header and Raw after a response', async () => {
    const state = loginResponse();
    renderPanel(state, spec(matched, login));
    // The decorative count of the Header tab is an element, the name is the text node.
    const tabs = screen.getAllByRole('tab').map((tab) => [...tab.childNodes].filter((node) => node.nodeType === Node.TEXT_NODE).map((node) => node.textContent).join(''));
    expect(tabs).toEqual(['Body', 'Header', 'Raw', 'Docs']);
    await fireEvent.click(screen.getByRole('tab', { name: 'Docs' }));
    expect(screen.getByRole('tabpanel').textContent).toContain('Exchanges reader credentials');
  });

  it('switches to Docs only for a header click after the panel showed, not when a late spec arrives', async () => {
    const { rerender } = renderPanel(loginResponse(), null);
    await rerender({ spec: { ...spec(matched, login), docsRequest: 3 } });
    expect(screen.getByRole('tab', { name: 'Body' }).getAttribute('aria-selected')).toBe('true');
    await rerender({ spec: { ...spec(matched, login), docsRequest: 4 } });
    expect(screen.getByRole('tab', { name: 'Docs' }).getAttribute('aria-selected')).toBe('true');
  });

  it('offers a labelled chooser for an ambiguous match and says "not in spec" without an error', async () => {
    const onChoose = vi.fn();
    const candidates = [endpoint(op('POST', '/session')), endpoint(op('POST', '/session', 'legacy/swagger.json'))];
    const { unmount } = renderPanel({ kind: 'idle' }, spec({ index: 1, key: 'S', kind: 'ambiguous', candidates }, null, onChoose));
    const chooser = screen.getByRole('combobox', { name: '2 operations match this request' }) as HTMLSelectElement;
    await fireEvent.change(chooser, { target: { value: chooser.options[2].value } });
    expect(onChoose).toHaveBeenCalledWith({ specId: 'legacy/swagger.json', method: 'POST', path: '/session' });
    unmount();

    renderPanel({ kind: 'idle' }, spec({ index: 1, key: 'P', kind: 'notInSpec', methods: ['POST'] }, null));
    expect(screen.getByText('not in spec')).toBeTruthy();
    expect(screen.getByText('The spec documents this path for POST.')).toBeTruthy();
    expect(screen.queryByRole('alert')).toBeNull();
  });

  it('collapses nested objects and does not expand a schema inside itself again', async () => {
    const book = op('GET', '/catalog/books/{id}');
    renderPanel({ kind: 'idle' }, spec({ ...matched, operation: endpoint(book) }, book));
    const shelf = screen.getAllByText('shelf')[0].closest('details') as HTMLDetailsElement;
    expect(shelf.open).toBe(false);
    shelf.open = true;
    expect(within(shelf).getByText('Book again, described above')).toBeTruthy();
  });
});
