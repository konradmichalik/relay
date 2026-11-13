// @vitest-environment jsdom
import { afterEach, describe, expect, it, vi } from 'vitest';
import { MOCK_ROOT } from '../ipc/mock-data';
import { AppState } from './app.svelte';
import { fakeIpc } from './fakeIpc';

afterEach(() => {
  localStorage.clear();
  sessionStorage.clear();
});

describe('newRequest', () => {
  it('adds a request to the end of the open file, with the base URL the file already uses', async () => {
    const app = new AppState(fakeIpc().ipc, vi.fn());
    await app.openFolder(MOCK_ROOT);
    await app.tabs.open(`${MOCK_ROOT}/catalog.http`, false);
    app.newRequest();
    const insert = app.insertRequest;
    expect(insert?.path).toBe(`${MOCK_ROOT}/catalog.http`);
    expect(insert?.text).toBe('### New request\nGET {{host}}/\n');
  });

  it('inserts again with a new sequence number each time', async () => {
    const app = new AppState(fakeIpc().ipc, vi.fn());
    await app.openFolder(MOCK_ROOT);
    await app.tabs.open(`${MOCK_ROOT}/catalog.http`, false);
    app.newRequest();
    const first = app.insertRequest?.seq ?? 0;
    app.newRequest();
    expect(app.insertRequest?.seq).toBe(first + 1);
  });

  it('says so when no editable file is open and changes nothing', async () => {
    const app = new AppState(fakeIpc().ipc, vi.fn());
    await app.openFolder(MOCK_ROOT);
    app.newRequest();
    expect(app.insertRequest).toBeNull();
    expect(app.toasts.items.some((toast) => toast.title === 'Open a file first')).toBe(true);
  });
});
