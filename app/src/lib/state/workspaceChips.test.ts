// @vitest-environment jsdom
import { describe, expect, it, vi } from 'vitest';
import type { RequestResult } from '../ipc/contract';
import { MOCK_ROOT } from '../ipc/mock-data';
import { AppState } from './app.svelte';
import { fakeIpc } from './fakeIpc';

const result = (id: string, status: number): RequestResult => ({
  id,
  file: 'catalog.http',
  line: 3,
  name: null,
  request: { method: 'GET', url: 'http://h/x' },
  response: { status, durationMs: 83, sizeBytes: 5 },
  checks: [],
  globalsSet: [],
  warnings: [],
  error: null,
});

describe('latest result per request', () => {
  it('keeps the chip of each request by file and key, and the newest result wins', async () => {
    const app = new AppState(fakeIpc().ipc, vi.fn());
    await app.openFolder(MOCK_ROOT);
    app.workspace.recordResult(result('catalog.http#List books', 200));
    app.workspace.recordResult(result('catalog.http#Missing book', 404));
    expect(app.workspace.chipFor('catalog.http', 'List books')).toMatchObject({ tone: 'ok', text: '200 · 83 ms' });
    expect(app.workspace.chipFor('catalog.http', 'Missing book')).toMatchObject({ tone: 'risk' });
    app.workspace.recordResult(result('catalog.http#Missing book', 200));
    expect(app.workspace.chipFor('catalog.http', 'Missing book')?.tone).toBe('ok');
    expect(app.workspace.chipFor('catalog.http', 'Cover image')).toBeNull();
  });

  it('forgets the chips when another folder opens', async () => {
    const app = new AppState(fakeIpc().ipc, vi.fn());
    await app.openFolder(MOCK_ROOT);
    app.workspace.recordResult(result('catalog.http#List books', 200));
    await app.openFolder('/mock/other');
    expect(app.workspace.chipFor('catalog.http', 'List books')).toBeNull();
  });

  it('uses the number key of an unnamed request like the history does', async () => {
    const app = new AppState(fakeIpc().ipc, vi.fn());
    await app.openFolder(MOCK_ROOT);
    app.workspace.recordResult(result('catalog.http#3', 200));
    expect(app.workspace.chipFor('catalog.http', '#3')?.text).toBe('200 · 83 ms');
  });
});
