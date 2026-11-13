import { EditorState } from '@codemirror/state';
import { describe, expect, it } from 'vitest';
import { findMatches, hitsField, setHits } from './searchHits';

describe('findMatches', () => {
  it('finds every non-overlapping occurrence, ignoring case', () => {
    expect(findMatches('Token token TOKEN', 'token')).toEqual([0, 6, 12]);
    expect(findMatches('aaaa', 'aa')).toEqual([0, 2]);
  });

  it('finds nothing for an empty query or a text without it', () => {
    expect(findMatches('abc', '')).toEqual([]);
    expect(findMatches('abc', 'x')).toEqual([]);
  });
});

describe('hitsField', () => {
  const state = () => EditorState.create({ doc: '{"token":1,"token2":2}', extensions: [hitsField] });

  it('keeps the matches of the query and marks the current one', () => {
    const next = state().update({ effects: setHits.of({ query: 'token', current: 1 }) }).state;
    const hits = next.field(hitsField);
    expect(hits.matches).toEqual([2, 12]);
    expect(hits.current).toBe(1);
  });

  it('follows the text when it changes while a query is set', () => {
    let next = state().update({ effects: setHits.of({ query: 'token', current: 0 }) }).state;
    next = next.update({ changes: { from: next.doc.length, insert: ' token' } }).state;
    expect(next.field(hitsField).matches).toHaveLength(3);
  });

  it('clears with an empty query', () => {
    let next = state().update({ effects: setHits.of({ query: 'token', current: 0 }) }).state;
    next = next.update({ effects: setHits.of({ query: '', current: 0 }) }).state;
    expect(next.field(hitsField).matches).toEqual([]);
  });
});
