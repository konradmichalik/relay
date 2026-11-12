import { describe, expect, it } from 'vitest';
import { matchScore, parseQuery, scoreFields } from './match';

describe('matchScore', () => {
  it('matches everything with an empty query', () => {
    expect(matchScore('', 'List books')).toBe(0);
  });

  it('ignores case and ranks a prefix over a word start over the middle of a word', () => {
    const prefix = matchScore('list', 'List books');
    const word = matchScore('books', 'List books');
    const inner = matchScore('ook', 'List books');
    expect(prefix).not.toBeNull();
    expect(word).not.toBeNull();
    expect(inner).not.toBeNull();
    expect(prefix!).toBeGreaterThan(word!);
    expect(word!).toBeGreaterThan(inner!);
  });

  it('treats path separators as word starts', () => {
    expect(matchScore('shelves', 'GET /api/shelves')).toBeGreaterThan(matchScore('helves', 'GET /api/shelves')!);
  });

  it('falls back to letters in order, closer letters first, below any substring', () => {
    const tight = matchScore('lsbk', 'List books');
    const loose = matchScore('lb', 'List of all books');
    expect(tight).not.toBeNull();
    expect(matchScore('lb', 'List books')).toBeGreaterThan(loose!);
    expect(matchScore('ook', 'List books')).toBeGreaterThan(tight!);
  });

  it('rejects letters out of order or missing', () => {
    expect(matchScore('kb', 'book')).toBeNull();
    expect(matchScore('zz', 'List books')).toBeNull();
  });
});

describe('scoreFields', () => {
  it('needs every word of the query in some field and adds up the best scores', () => {
    const fields = ['List books', 'GET /books', 'catalog.http'];
    expect(scoreFields('get catalog', fields)).not.toBeNull();
    expect(scoreFields('post catalog', fields)).toBeNull();
    expect(scoreFields('  ', fields)).toBe(0);
  });
});

describe('parseQuery', () => {
  it('reads a leading prefix as a group filter', () => {
    expect(parseQuery('> side')).toEqual({ group: 'command', text: 'side' });
    expect(parseQuery('#books')).toEqual({ group: 'request', text: 'books' });
    expect(parseQuery('$host')).toEqual({ group: 'variable', text: 'host' });
    expect(parseQuery('  list ')).toEqual({ group: null, text: 'list' });
  });
});
