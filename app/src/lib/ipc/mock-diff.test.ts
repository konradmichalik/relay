import { describe, expect, it } from 'vitest';
import { MOCK_LIST_BOOKS_KEY, mockDiff, type MockSide } from './mock-diff';
import { MockIpc } from './mock';

const json = (value: unknown): MockSide['body'] => ({ contentType: 'application/json', data: JSON.stringify(value), base64: false });
const side = (status: number | null, body: MockSide['body'], headers: [string, string][] = [], truncated = false): MockSide => ({
  status,
  headers,
  body,
  truncated,
});

describe('mockDiff, the stand-in for relay_core::diff', () => {
  it('compares status, headers without case and JSON fields by pointer', () => {
    const before = side(200, json({ id: 1, book: { title: 'A', 'a/b': 1 }, old: true, tags: ['x'] }), [
      ['Content-Type', 'application/json'],
      ['Date', 'Mon'],
    ]);
    const after = side(404, json({ id: 1, book: { title: 'B', 'a/b': 2 }, tags: ['x', 'y'] }), [
      ['content-type', 'application/json'],
      ['Date', 'Tue'],
      ['X-New', '1'],
    ]);

    const diff = mockDiff(before, after);

    expect(diff.status).toEqual({ before: 200, after: 404 });
    expect(diff.headers).toEqual([
      { name: 'Date', change: 'changed', before: 'Mon', after: 'Tue', volatile: true },
      { name: 'X-New', change: 'added', before: null, after: '1', volatile: false },
    ]);
    expect(diff.body).toEqual({
      kind: 'json',
      changes: [
        { pointer: '/book/title', change: 'changed', before: 'A', after: 'B' },
        { pointer: '/book/a~1b', change: 'changed', before: 1, after: 2 },
        { pointer: '/tags/1', change: 'added', after: 'y' },
        { pointer: '/old', change: 'removed', before: true },
      ],
      arrays: [{ pointer: '/tags', before: 1, after: 2 }],
      omitted: 0,
    });
    expect(diff.partial).toBe(false);
  });

  it('diffs text by line, sizes for binary, and marks a cut body as partial', () => {
    const text = (data: string): MockSide['body'] => ({ contentType: 'text/html', data, base64: false });
    const lines = mockDiff(side(500, text('a\nb\nc')), side(200, text('a\nB\nc'), [], true));
    const binary = mockDiff(side(200, { contentType: 'image/png', data: 'AAAA', base64: true }), side(200, { contentType: 'image/png', data: 'AAAAAAAA', base64: true }));
    const same = mockDiff(side(200, json({ a: 1 })), side(200, json({ a: 1 })));

    expect(lines.body).toEqual({
      kind: 'text',
      hunks: [
        {
          beforeStart: 1,
          afterStart: 1,
          lines: [
            { op: 'same', text: 'a' },
            { op: 'removed', text: 'b' },
            { op: 'added', text: 'B' },
            { op: 'same', text: 'c' },
          ],
        },
      ],
      added: 1,
      removed: 1,
      omitted: 0,
    });
    expect(lines.partial).toBe(true);
    expect(binary.body).toEqual({ kind: 'opaque', reason: 'binary', beforeSize: 3, afterSize: 6 });
    expect(same.body).toEqual({ kind: 'equal', size: 7 });
  });

  it('serves seeded history that differs, and rejects an unknown entry', async () => {
    const ipc = new MockIpc({ stepDelayMs: 0, seedHistory: true });
    const { entries } = await ipc.history(MOCK_LIST_BOOKS_KEY);
    expect(entries.length).toBeGreaterThanOrEqual(3);

    const diff = await ipc.diffHistory(MOCK_LIST_BOOKS_KEY, entries[entries.length - 1].id, entries[entries.length - 2].id);

    expect(diff.body.kind).toBe('json');
    await expect(ipc.diffHistory(MOCK_LIST_BOOKS_KEY, 'nope', entries[0].id)).rejects.toMatchObject({ kind: 'usage.unknown_body' });
    expect((await new MockIpc({ stepDelayMs: 0 }).history(MOCK_LIST_BOOKS_KEY)).entries).toEqual([]);
  });
});
