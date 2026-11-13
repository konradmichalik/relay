// The "Diff" response tab in the browser mock: the seeded history it compares, and fixed diffs
// that show each body kind (JSON, text, binary). It does not compare anything; the real rules
// live in `relay_core::diff`.
import type { HistoryEntry } from './contract';
import type { BodyDiff, HeaderChange, ResponseDiff } from './diff-contract';
import type { MockBody } from './mock-run';

export interface MockSide {
  status: number | null;
  body: MockBody | null;
  truncated: boolean;
}

const HEADERS: HeaderChange[] = [
  { name: 'cache-control', change: 'changed', before: 'max-age=60', after: 'max-age=30', volatile: false },
  { name: 'date', change: 'changed', before: 'Tue, 10 Nov 2026 09:12:40 GMT', after: 'Wed, 11 Nov 2026 17:40:09 GMT', volatile: true },
  { name: 'x-request-id', change: 'changed', before: 'req-7f3a', after: 'req-9c21', volatile: true },
];

const JSON_BODY: BodyDiff = {
  kind: 'json',
  changes: [
    { pointer: '/items/1', change: 'added', after: { id: 2, title: 'Paper Rivers', author: 'Jonas Ilg', year: 2010, genre: 'poetry', tags: ['river'], shelf: 3 } },
    { pointer: '/total', change: 'changed', before: 41, after: 42 },
    { pointer: '/nextCursor', change: 'added', after: 'b1' },
  ],
  arrays: [{ pointer: '/items', before: 1, after: 2 }],
  omitted: 0,
};

const TEXT_BODY: BodyDiff = {
  kind: 'text',
  hunks: [
    {
      beforeStart: 1,
      afterStart: 1,
      lines: [
        { op: 'removed', text: '<!doctype html>' },
        { op: 'removed', text: '<html>' },
        { op: 'removed', text: '<head><title>502 Bad Gateway</title></head>' },
        { op: 'added', text: '{' },
        { op: 'added', text: '  "items": [' },
      ],
    },
  ],
  added: 2,
  removed: 3,
  omitted: 0,
};

const isJson = (body: MockBody | null): boolean => body?.contentType === 'application/json';
const size = (body: MockBody | null): number =>
  !body ? 0 : body.base64 ? Math.floor((body.data.length * 3) / 4) : new TextEncoder().encode(body.data).length;

/** A fixed diff of the kind the two bodies would give, with their real status and sizes. */
export function mockDiff(before: MockSide, after: MockSide): ResponseDiff {
  const binary = before.body?.base64 || after.body?.base64;
  const body: BodyDiff = binary
    ? { kind: 'opaque', reason: 'binary', beforeSize: size(before.body), afterSize: size(after.body) }
    : isJson(before.body) && isJson(after.body)
      ? JSON_BODY
      : TEXT_BODY;
  return {
    status: { before: before.status, after: after.status },
    headers: binary ? [] : HEADERS,
    body,
    partial: before.truncated || after.truncated,
  };
}

export const MOCK_LIST_BOOKS_KEY = 'catalog.http#List books';
export const MOCK_COVER_KEY = 'catalog.http#Cover image';

interface Seed {
  entry: HistoryEntry;
  body: MockBody;
}

const HOUR_MS = 60 * 60 * 1000;

function seed(key: string, index: number, ageMs: number, status: number, body: MockBody, headers: [string, string][], bodyTruncated = false): Seed {
  const url = key === MOCK_COVER_KEY ? 'http://localhost:8787/catalog/books/1/cover.png' : 'http://localhost:8787/catalog/books?limit=2';
  return {
    entry: {
      id: `mock-seed-${key.split('#')[1].replaceAll(' ', '-').toLowerCase()}-${index}`,
      timestampMs: Date.now() - ageMs,
      environment: 'local',
      method: 'GET',
      url,
      status,
      durationMs: 60 + index * 7,
      sizeBytes: size(body),
      headers: [['content-type', body.contentType], ['content-length', String(size(body))], ...headers],
      bodyTruncated,
      checks: [],
      error: null,
      redirects: [],
    },
    body,
  };
}

const page = (items: unknown[], total: number, extra: Record<string, unknown> = {}): MockBody => ({
  contentType: 'application/json',
  data: JSON.stringify({ items, total, ...extra }, null, 2),
  base64: false,
});

/** Earlier responses of `List books` and `Cover image`, oldest first, so the Diff tab has something to show. */
export function mockSeededHistory(): Map<string, Seed[]> {
  const quiet = { id: 1, title: 'The Quiet Shelf', author: 'Ada Brenner', year: 1998, genre: 'fiction', tags: ['library'] };
  const rivers = { id: 2, title: 'Paper Rivers', author: 'Jonas Ilg', year: 2010, genre: 'poetry', tags: ['river'], shelf: 3 };
  const error: MockBody = {
    contentType: 'text/html',
    data: '<!doctype html>\n<html>\n<head><title>502 Bad Gateway</title></head>\n<body>\n<h1>Bad Gateway</h1>\n<p>upstream catalog did not answer</p>\n</body>\n</html>',
    base64: false,
  };
  const cached: [string, string][] = [
    ['cache-control', 'max-age=60'],
    ['date', 'Tue, 10 Nov 2026 09:12:40 GMT'],
    ['x-request-id', 'req-7f3a'],
  ];
  return new Map([
    [
      MOCK_LIST_BOOKS_KEY,
      [
        seed(MOCK_LIST_BOOKS_KEY, 1, 50 * HOUR_MS, 502, error, [['date', 'Tue, 10 Nov 2026 08:01:02 GMT']], true),
        seed(MOCK_LIST_BOOKS_KEY, 2, 26 * HOUR_MS, 200, page([quiet], 41), cached),
        seed(MOCK_LIST_BOOKS_KEY, 3, 2 * HOUR_MS, 200, page([quiet, rivers], 42, { nextCursor: 'b1' }), [
          ['cache-control', 'max-age=30'],
          ['date', 'Wed, 11 Nov 2026 17:40:09 GMT'],
          ['x-request-id', 'req-9c21'],
        ]),
      ],
    ],
    [MOCK_COVER_KEY, [seed(MOCK_COVER_KEY, 1, 26 * HOUR_MS, 200, { contentType: 'image/png', data: 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAA=', base64: true }, [])]],
  ]);
}
