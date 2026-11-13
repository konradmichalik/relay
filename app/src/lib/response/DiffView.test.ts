// @vitest-environment jsdom
import { fireEvent, render, screen, waitFor, within } from '@testing-library/svelte';
import { describe, expect, it, vi } from 'vitest';
import type { History, HistoryEntry, ResponseDiff } from '../ipc/contract';
import type { ResponseState } from '../views';
import ResponsePanel from './ResponsePanel.svelte';

const dataUrl = (text: string): string => `data:application/json;base64,${btoa(text)}`;

function entry(index: number): HistoryEntry {
  return {
    id: `e${index}`,
    timestampMs: Date.UTC(2026, 10, 11, 9, index),
    environment: 'local',
    method: 'GET',
    url: 'http://localhost:8787/catalog/books',
    status: 200,
    durationMs: 50,
    sizeBytes: 20,
    headers: [['Content-Type', 'application/json']],
    bodyTruncated: false,
    checks: [],
    error: null,
    redirects: [],
  };
}

const history: History = { key: 'catalog.http#List books', entries: [entry(1), entry(2), entry(3)] };

const live: ResponseState = {
  kind: 'done',
  method: 'GET',
  url: 'http://localhost:8787/catalog/books',
  response: { status: 404, durationMs: 50, sizeBytes: 20, timings: { dnsMs: null, connectMs: null, tlsMs: null, firstByteMs: null, downloadMs: null, totalMs: 50 }, headers: [['Content-Type', 'application/json']], redirects: [] },
  bodyUrl: dataUrl('{"total":42,"items":[]}'),
  bodySource: { runId: 'run-1', requestId: 'catalog.http#List books' },
  result: {
    id: 'catalog.http#List books',
    file: 'catalog.http',
    line: 3,
    name: 'List books',
    request: { method: 'GET', url: 'http://localhost:8787/catalog/books' },
    response: { status: 404, durationMs: 50, sizeBytes: 20 },
    checks: [],
    globalsSet: [],
    warnings: [],
    error: null,
  },
};

const DIFF: ResponseDiff = {
  status: { before: 200, after: 404 },
  headers: [
    { name: 'Date', change: 'changed', before: 'Mon', after: 'Tue', volatile: true },
    { name: 'Cache-Control', change: 'removed', before: 'max-age=60', after: null, volatile: false },
  ],
  body: {
    kind: 'json',
    changes: [
      { pointer: '/total', change: 'changed', before: 41, after: 42 },
      { pointer: '/nextCursor', change: 'removed', before: 'b1' },
    ],
    arrays: [{ pointer: '/items', before: 2, after: 0 }],
    omitted: 0,
  },
  partial: false,
};

function renderPanel(options: { history?: History; position?: number | null } = {}) {
  const diffHistory = vi.fn(async () => DIFF);
  const result = render(ResponsePanel, {
    state: live,
    history: options.history ?? history,
    position: options.position ?? null,
    onNavigate: vi.fn(),
    onCancel: vi.fn(),
    historyBodyUrl: (id: string) => dataUrl(`{"id":"${id}"}`),
    onSaveBody: vi.fn(),
    diffHistory,
  });
  return { ...result, diffHistory };
}

describe('Diff tab', () => {
  it('is offered only when the request has an earlier response', () => {
    renderPanel({ history: { ...history, entries: [entry(1)] } });

    expect(screen.queryByRole('tab', { name: 'Diff' })).toBeNull();
  });

  it('compares with the previous response and summarises status, headers and fields', async () => {
    const { diffHistory } = renderPanel();

    await fireEvent.click(screen.getByRole('tab', { name: 'Diff' }));

    expect(diffHistory).toHaveBeenCalledWith('catalog.http#List books', 'e3', 'e2');
    expect(await screen.findByText('Status 200 → 404 · 1 header · 2 fields changed')).toBeTruthy();
    expect(screen.getByText(/Compared with response 2 of 3/)).toBeTruthy();
    const headers = screen.getByRole('region', { name: 'Differences to an earlier response' });
    expect(within(headers).getByRole('rowheader', { name: 'Cache-Control' }).closest('tr')?.textContent).toContain('removed');
    expect(within(headers).queryByRole('rowheader', { name: 'Date' })).toBeNull();
    expect(screen.getByText('/items: 2 → 0 items, compared by index')).toBeTruthy();
  });

  it('shows volatile headers on request', async () => {
    renderPanel();
    await fireEvent.click(screen.getByRole('tab', { name: 'Diff' }));
    await screen.findByText(/fields changed/);

    await fireEvent.click(screen.getByRole('checkbox', { name: /Volatile headers \(1\)/ }));

    expect(screen.getByRole('rowheader', { name: 'Date' })).toBeTruthy();
    expect(screen.getByText('Status 200 → 404 · 2 headers · 2 fields changed')).toBeTruthy();
  });

  it('picks an older base with the buttons and with { and }', async () => {
    const { diffHistory } = renderPanel();
    await fireEvent.click(screen.getByRole('tab', { name: 'Diff' }));
    const older = screen.getByRole('button', { name: 'Older base ({)' });
    const newer = screen.getByRole('button', { name: 'Newer base (})' });
    expect(newer.hasAttribute('disabled')).toBe(true);

    await fireEvent.click(older);
    expect(diffHistory).toHaveBeenLastCalledWith('catalog.http#List books', 'e3', 'e1');
    expect(older.hasAttribute('disabled')).toBe(true);

    await fireEvent.keyDown(window, { key: '}', shiftKey: true });
    expect(diffHistory).toHaveBeenLastCalledWith('catalog.http#List books', 'e3', 'e2');
    await fireEvent.keyDown(window, { key: '{', shiftKey: true });
    expect(diffHistory).toHaveBeenLastCalledWith('catalog.http#List books', 'e3', 'e1');
  });

  it('reveals a changed field in the JSON body; removed fields are not links', async () => {
    renderPanel();
    await fireEvent.click(screen.getByRole('tab', { name: 'Diff' }));

    const total = await screen.findByRole('button', { name: 'Show /total in the body' });
    expect(screen.queryByRole('button', { name: /\/nextCursor/ })).toBeNull();
    await fireEvent.click(total);

    expect(screen.getByRole('tab', { name: 'Body' }).getAttribute('aria-selected')).toBe('true');
  });

  it('keeps the Diff tab while [ steps to an older response', async () => {
    const { diffHistory, rerender } = renderPanel();
    await fireEvent.click(screen.getByRole('tab', { name: 'Diff' }));

    await rerender({ position: 2 });

    await waitFor(() => expect(screen.getByRole('tab', { name: 'Diff' }).getAttribute('aria-selected')).toBe('true'));
    expect(diffHistory).toHaveBeenLastCalledWith('catalog.http#List books', 'e2', 'e1');
  });
});
