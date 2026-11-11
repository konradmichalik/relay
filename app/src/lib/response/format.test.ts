import { describe, expect, it } from 'vitest';
import { bodyKind, headerValue, viewsFor } from './contentType';
import { decodeText, formatJson, formatSize, formatXml, hexDump } from './format';

const bytes = (text: string): Uint8Array => new TextEncoder().encode(text);
const joined = (text: string, complete = true, limit?: number): string | null =>
  formatJson(text, complete, limit)?.value.map((segment) => segment.text).join('') ?? null;

describe('body kind and views', () => {
  it('detects the kind from Content-Type', () => {
    expect(bodyKind('application/json; charset=utf-8', bytes('{}'))).toBe('json');
    expect(bodyKind('application/problem+json', bytes('{}'))).toBe('json');
    expect(bodyKind('text/html', bytes('<p>'))).toBe('html');
    expect(bodyKind('application/atom+xml', bytes('<a/>'))).toBe('xml');
    expect(bodyKind('image/png', new Uint8Array([0x89, 0x50]))).toBe('image');
    expect(bodyKind('text/plain', bytes('hi'))).toBe('text');
    expect(bodyKind('application/json', new Uint8Array())).toBe('empty');
  });

  it('sniffs bodies without a useful type', () => {
    expect(bodyKind(null, bytes('plain words'))).toBe('text');
    expect(bodyKind('application/octet-stream', new Uint8Array([0, 1, 2]))).toBe('binary');
    expect(bodyKind(null, new Uint8Array([0xff, 0xfe, 0x41]))).toBe('binary');
  });

  it('offers views per kind, the default first', () => {
    expect(viewsFor('json')).toEqual(['json', 'text', 'hex']);
    expect(viewsFor('html')).toEqual(['source', 'preview', 'hex']);
    expect(viewsFor('xml')[0]).toBe('source');
    expect(viewsFor('image')).toEqual(['preview', 'hex']);
    expect(viewsFor('binary')).toEqual(['info', 'hex']);
  });

  it('finds headers case-insensitively', () => {
    expect(headerValue([['Content-Type', 'text/html']], 'content-type')).toBe('text/html');
    expect(headerValue([], 'content-type')).toBeNull();
  });
});

describe('formatJson', () => {
  it('indents and keeps key order and number precision', () => {
    expect(joined('{"b":1,"a":[12345678901234567890,true,null],"e":{},"f":[]}')).toBe(
      '{\n  "b": 1,\n  "a": [\n    12345678901234567890,\n    true,\n    null\n  ],\n  "e": {},\n  "f": []\n}',
    );
  });

  it('marks keys, strings, numbers and literals', () => {
    const kinds = formatJson('{"k":"v","n":-1.5e3,"t":false}', true)?.value.filter((s) => s.kind !== 'plain');
    expect(kinds?.map((s) => [s.kind, s.text])).toEqual([
      ['key', '"k"'],
      ['string', '"v"'],
      ['key', '"n"'],
      ['number', '-1.5e3'],
      ['key', '"t"'],
      ['literal', 'false'],
    ]);
  });

  it('returns null for invalid JSON', () => {
    expect(formatJson('{"a":', true)).toBeNull();
    expect(formatJson('<html>', true)).toBeNull();
  });

  it('stops at the cap instead of formatting everything', () => {
    const big = JSON.stringify(Array.from({ length: 50_000 }, (_, i) => ({ id: i, name: `item ${i}` })));
    const result = formatJson(big, true, 1000);
    expect(result?.truncated).toBe(true);
    const length = result?.value.reduce((sum, s) => sum + s.text.length, 0) ?? 0;
    expect(length).toBeLessThan(1100);
  });

  it('formats the start of a body without validating it', () => {
    const result = formatJson('{"items":[1,2,', false);
    expect(result?.truncated).toBe(true);
    expect(joined('{"items":[1,2,', false)).toContain('"items": [');
  });
});

describe('text helpers', () => {
  it('caps decoded text', () => {
    expect(decodeText(bytes('abcdef'), 3)).toEqual({ value: 'abc', truncated: true });
    expect(decodeText(bytes('äb'), 1).value).toBe('');
  });

  it('dumps hex with offset and ASCII', () => {
    expect(hexDump(bytes('Hi\n')).value).toBe('00000000  48 69 0a' + ' '.repeat(39) + '  Hi.');
    expect(hexDump(new Uint8Array(40), 16)).toMatchObject({ truncated: true });
  });

  it('indents XML and keeps text elements on one line', () => {
    expect(formatXml('<?xml version="1.0"?><a><b>x</b><c/></a>').value).toBe(
      '<?xml version="1.0"?>\n<a>\n  <b>x</b>\n  <c/>\n</a>',
    );
  });

  it('formats sizes', () => {
    expect(formatSize(84)).toBe('84 B');
    expect(formatSize(1229)).toBe('1.2 KB');
    expect(formatSize(4.2 * 1024 * 1024)).toBe('4.2 MB');
  });
});

describe('readable JSON strings', () => {
  it('shows unicode escapes as characters, as PHP and other backends send them', () => {
    expect(joined('{"title":"Einf\\u00fchrung","emoji":"\\ud83d\\ude00"}')).toBe(
      '{\n  "title": "Einführung",\n  "emoji": "😀"\n}',
    );
  });

  it('leaves an escaped backslash followed by u alone', () => {
    expect(joined('["\\\\u00fc"]')).toBe('[\n  "\\\\u00fc"\n]');
  });

  it('keeps escapes that would change the JSON or hide characters', () => {
    expect(joined('["\\u0022","\\u005c","\\u000a","a\\"b","\\ud83d"]')).toBe(
      '[\n  "\\u0022",\n  "\\u005c",\n  "\\u000a",\n  "a\\"b",\n  "\\ud83d"\n]',
    );
  });
});
