// A small stand-in for `relay_core::diff` (the "Diff" response tab) and the seeded history the
// browser mock shows it with. Same rules and shapes as the core, without its size limits and
// with a plain line diff; tests of the real rules live in `crates/relay-core/src/diff`.
import type { HistoryEntry } from './contract';
import type { DiffHunk, DiffLine, HeaderChange, JsonChange, ArrayLength, ResponseDiff } from './diff-contract';
import type { MockBody } from './mock-run';

export interface MockSide {
  status: number | null;
  headers: [string, string][];
  body: MockBody | null;
  truncated: boolean;
}

const VOLATILE = new Set(['age', 'date', 'etag', 'expires', 'last-modified', 'x-request-id', 'x-runtime', 'x-ratelimit-remaining', 'x-ratelimit-reset']);
const CONTEXT = 2;

export function mockDiff(before: MockSide, after: MockSide): ResponseDiff {
  return {
    status: { before: before.status, after: after.status },
    headers: diffHeaders(before.headers, after.headers),
    body: diffBody(before.body, after.body),
    partial: before.truncated || after.truncated,
  };
}

function grouped(headers: [string, string][]): Map<string, [string, string]> {
  const groups = new Map<string, [string, string]>();
  for (const [name, value] of headers) {
    const key = name.toLowerCase();
    const group = groups.get(key);
    groups.set(key, group ? [group[0], `${group[1]}, ${value}`] : [name, value]);
  }
  return groups;
}

function diffHeaders(before: [string, string][], after: [string, string][]): HeaderChange[] {
  const old = grouped(before);
  const next = grouped(after);
  const change = (name: string, kind: HeaderChange['change'], from: string | null, to: string | null): HeaderChange => ({
    name,
    change: kind,
    before: from,
    after: to,
    volatile: VOLATILE.has(name.toLowerCase()),
  });
  const changes: HeaderChange[] = [];
  for (const [key, [name, value]] of old) {
    const current = next.get(key);
    if (!current) changes.push(change(name, 'removed', value, null));
    else if (current[1] !== value) changes.push(change(current[0], 'changed', value, current[1]));
  }
  for (const [key, [name, value]] of next) {
    if (!old.has(key)) changes.push(change(name, 'added', null, value));
  }
  return changes;
}

const size = (body: MockBody | null): number =>
  !body ? 0 : body.base64 ? Math.floor((body.data.length * 3) / 4) : new TextEncoder().encode(body.data).length;

function parsed(body: MockBody | null): { value: unknown } | null {
  if (!body || body.base64) return null;
  try {
    return { value: JSON.parse(body.data) };
  } catch {
    return null;
  }
}

function diffBody(before: MockBody | null, after: MockBody | null): ResponseDiff['body'] {
  if ((before?.data ?? '') === (after?.data ?? '') && before?.base64 === after?.base64) return { kind: 'equal', size: size(after) };
  const old = parsed(before);
  const next = parsed(after);
  if (old && next) {
    const out = { changes: [] as JsonChange[], arrays: [] as ArrayLength[] };
    walk(old.value, next.value, '', out);
    return { kind: 'json', ...out, omitted: 0 };
  }
  if (before?.base64 || after?.base64) return { kind: 'opaque', reason: 'binary', beforeSize: size(before), afterSize: size(after) };
  return diffText(before?.data ?? '', after?.data ?? '');
}

const isObject = (value: unknown): value is Record<string, unknown> => typeof value === 'object' && value !== null && !Array.isArray(value);
const token = (key: string | number) => `/${String(key).replaceAll('~', '~0').replaceAll('/', '~1')}`;

function walk(before: unknown, after: unknown, pointer: string, out: { changes: JsonChange[]; arrays: ArrayLength[] }): void {
  if (isObject(before) && isObject(after)) {
    for (const [key, value] of Object.entries(after)) {
      if (key in before) walk(before[key], value, pointer + token(key), out);
      else out.changes.push({ pointer: pointer + token(key), change: 'added', after: value });
    }
    for (const [key, value] of Object.entries(before)) {
      if (!(key in after)) out.changes.push({ pointer: pointer + token(key), change: 'removed', before: value });
    }
    return;
  }
  if (Array.isArray(before) && Array.isArray(after)) {
    if (before.length !== after.length) out.arrays.push({ pointer, before: before.length, after: after.length });
    for (let index = 0; index < Math.max(before.length, after.length); index++) {
      const at = pointer + token(index);
      if (index >= before.length) out.changes.push({ pointer: at, change: 'added', after: after[index] });
      else if (index >= after.length) out.changes.push({ pointer: at, change: 'removed', before: before[index] });
      else walk(before[index], after[index], at, out);
    }
    return;
  }
  if (JSON.stringify(before) !== JSON.stringify(after)) out.changes.push({ pointer, change: 'changed', before, after });
}

function diffText(before: string, after: string): ResponseDiff['body'] {
  const a = before === '' ? [] : before.split('\n');
  const b = after === '' ? [] : after.split('\n');
  const lengths = Array.from({ length: a.length + 1 }, () => new Array<number>(b.length + 1).fill(0));
  for (let i = a.length - 1; i >= 0; i--) {
    for (let j = b.length - 1; j >= 0; j--) {
      lengths[i][j] = a[i] === b[j] ? lengths[i + 1][j + 1] + 1 : Math.max(lengths[i + 1][j], lengths[i][j + 1]);
    }
  }
  const ops: (DiffLine & { at: [number, number] })[] = [];
  let i = 0;
  let j = 0;
  while (i < a.length || j < b.length) {
    const at: [number, number] = [i + 1, j + 1];
    if (i < a.length && j < b.length && a[i] === b[j]) {
      ops.push({ op: 'same', text: a[i], at });
      i++;
      j++;
    } else if (i < a.length && (j === b.length || lengths[i + 1][j] >= lengths[i][j + 1])) {
      ops.push({ op: 'removed', text: a[i++], at });
    } else {
      ops.push({ op: 'added', text: b[j++], at });
    }
  }
  // Changes closer than twice the context share one hunk, as in the core.
  const changed = ops.flatMap((op, index) => (op.op === 'same' ? [] : [index]));
  const hunks: DiffHunk[] = [];
  for (let k = 0; k < changed.length; k++) {
    const start = Math.max(0, changed[k] - CONTEXT);
    let end = changed[k];
    while (k + 1 < changed.length && changed[k + 1] <= end + 2 * CONTEXT + 1) end = changed[++k];
    const lines = ops.slice(start, Math.min(end + CONTEXT, ops.length - 1) + 1).map(({ op, text }) => ({ op, text }));
    hunks.push({ beforeStart: ops[start].at[0], afterStart: ops[start].at[1], lines });
  }
  const count = (kind: DiffLine['op']) => ops.filter((op) => op.op === kind).length;
  return { kind: 'text', hunks, added: count('added'), removed: count('removed'), omitted: 0 };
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
