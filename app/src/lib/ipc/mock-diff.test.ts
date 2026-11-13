import { describe, expect, it } from 'vitest';
import { MOCK_LIST_BOOKS_KEY } from './mock-diff';
import { MockIpc } from './mock';

describe('mock diff of the seeded history', () => {
  it('shows a JSON diff, a text diff of a cut page, and rejects an unknown entry', async () => {
    const ipc = new MockIpc({ stepDelayMs: 0, seedHistory: true });
    const { entries } = await ipc.history(MOCK_LIST_BOOKS_KEY);
    const [error, older, newer] = entries.map((entry) => entry.id);

    const json = await ipc.diffHistory(MOCK_LIST_BOOKS_KEY, newer, older);
    const text = await ipc.diffHistory(MOCK_LIST_BOOKS_KEY, older, error);

    expect(json.body.kind).toBe('json');
    expect(json.status).toEqual({ before: 200, after: 200 });
    expect(json.partial).toBe(false);
    expect(text.body.kind).toBe('text');
    expect(text.status).toEqual({ before: 502, after: 200 });
    expect(text.partial).toBe(true);
    await expect(ipc.diffHistory(MOCK_LIST_BOOKS_KEY, 'nope', error)).rejects.toMatchObject({ kind: 'usage.unknown_body' });
    expect((await new MockIpc({ stepDelayMs: 0 }).history(MOCK_LIST_BOOKS_KEY)).entries).toEqual([]);
  });
});
