// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import type { ResponseDiff } from '../ipc/contract';
import { diffCurrent, diffSummary, formatValue, isDiffKey, shownHeaders } from './diff';

const base: ResponseDiff = {
  status: { before: 200, after: 404 },
  headers: [
    { name: 'Date', change: 'changed', before: 'Mon', after: 'Tue', volatile: true },
    { name: 'Cache-Control', change: 'removed', before: 'max-age=60', after: null, volatile: false },
    { name: 'X-New', change: 'added', before: null, after: '1', volatile: false },
  ],
  body: { kind: 'json', changes: [{ pointer: '/a', change: 'changed', before: 1, after: 2 }], arrays: [], omitted: 2 },
  partial: false,
};

describe('diffCurrent', () => {
  it('is the browsed position, or the newest entry for the live response', () => {
    expect(diffCurrent(2, 3, true)).toBe(2);
    expect(diffCurrent(null, 3, true)).toBe(3);
  });

  it('is null without an earlier response to compare with', () => {
    expect(diffCurrent(1, 3, true)).toBeNull();
    expect(diffCurrent(null, 1, true)).toBeNull();
    expect(diffCurrent(null, 3, false)).toBeNull();
  });
});

describe('diffSummary', () => {
  it('names the status change, counts headers without volatile ones, and fields', () => {
    expect(diffSummary(base, false)).toBe('Status 200 → 404 · 2 headers · 3 fields changed');
    expect(diffSummary(base, true)).toBe('Status 200 → 404 · 3 headers · 3 fields changed');
  });

  it('describes text, opaque and equal bodies and unchanged parts', () => {
    const text: ResponseDiff = { ...base, status: { before: 200, after: 200 }, headers: [], body: { kind: 'text', hunks: [], added: 4, removed: 1, omitted: 0 } };
    const opaque: ResponseDiff = { ...text, body: { kind: 'opaque', reason: 'binary', beforeSize: 3, afterSize: 3 } };
    const equal: ResponseDiff = { ...text, body: { kind: 'equal', size: 3 } };
    const failed: ResponseDiff = { ...equal, status: { before: null, after: 200 }, headers: [base.headers[1]] };

    expect(diffSummary(text, false)).toBe('Status 200 · +4 −1 lines');
    expect(diffSummary(opaque, false)).toBe('Status 200 · body sizes equal');
    expect(diffSummary(equal, false)).toBe('No differences');
    expect(diffSummary(failed, false)).toBe('Status no response → 200 · 1 header');
  });
});

describe('shownHeaders', () => {
  it('hides volatile changes unless asked', () => {
    expect(shownHeaders(base.headers, false).map((header) => header.name)).toEqual(['Cache-Control', 'X-New']);
    expect(shownHeaders(base.headers, true)).toHaveLength(3);
  });
});

describe('formatValue', () => {
  it('writes JSON compactly and cuts long values', () => {
    expect(formatValue({ a: [1, 'x'] })).toBe('{"a":[1,"x"]}');
    expect(formatValue(null)).toBe('null');
    const long = formatValue('y'.repeat(500));
    expect(long.length).toBeLessThanOrEqual(201);
    expect(long.endsWith('…')).toBe(true);
  });
});

describe('isDiffKey', () => {
  const key = (init: KeyboardEventInit) => new KeyboardEvent('keydown', init);

  it('takes { and } for the base, never [ or ] of the history stepper', () => {
    expect(isDiffKey(key({ key: '{', shiftKey: true }))).toBe('older');
    expect(isDiffKey(key({ key: '}', shiftKey: true }))).toBe('newer');
    // German layouts type braces with ⌥8 and ⌥9.
    expect(isDiffKey(key({ key: '{', altKey: true, shiftKey: false }))).toBe('older');
    expect(isDiffKey(key({ key: '[' }))).toBeNull();
    expect(isDiffKey(key({ key: '{', metaKey: true }))).toBeNull();
  });
});
