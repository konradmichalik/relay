import { describe, expect, it } from 'vitest';
import { isCurlCommand, pasteInsertion } from './paste';

const converted = '### Imported from curl\nGET https://example.test/a\n';

function apply(doc: string, from: number, to = from): { text: string; cursor: number } {
  const change = pasteInsertion(doc, from, to, converted);
  return { text: doc.slice(0, change.from) + change.insert + doc.slice(change.to), cursor: change.cursor };
}

describe('isCurlCommand', () => {
  it('accepts curl with a space or a line continuation', () => {
    expect(isCurlCommand('  curl https://example.test\n')).toBe(true);
    expect(isCurlCommand('curl\\\n  -X POST https://example.test')).toBe(true);
    expect(isCurlCommand('curl\\\r\n  https://example.test')).toBe(true);
  });

  it('rejects anything else', () => {
    expect(isCurlCommand('curly braces')).toBe(false);
    expect(isCurlCommand('GET https://example.test')).toBe(false);
    expect(isCurlCommand('# curl https://example.test')).toBe(false);
  });
});

describe('pasteInsertion', () => {
  it('fills an empty file', () => {
    expect(apply('', 0)).toEqual({ text: converted, cursor: converted.length - 1 });
  });

  it('appends after the last request with one blank line', () => {
    const doc = '### A\nGET /a\n';
    const { text, cursor } = apply(doc, doc.length);
    expect(text).toBe(`### A\nGET /a\n\n${converted}`);
    expect(text.slice(0, cursor).endsWith('GET https://example.test/a')).toBe(true);
  });

  it('goes between two requests on lines of its own', () => {
    const doc = '### A\nGET /a\n\n### B\nGET /b\n';
    expect(apply(doc, doc.indexOf('\n### B')).text).toBe(`### A\nGET /a\n\n${converted}\n### B\nGET /b\n`);
  });

  it('adds a ### line before text that is not a separator', () => {
    const doc = 'GET /a\n\nGET /b\n';
    expect(apply(doc, doc.indexOf('\nGET /b')).text).toBe(`GET /a\n\n${converted}\n###\nGET /b\n`);
  });

  it('adds a ### line before the request when the conversion has none', () => {
    const change = pasteInsertion('GET /a', 6, 6, 'GET /b');
    expect(change.insert).toBe('\n\n###\nGET /b\n');
  });

  it('replaces the selection', () => {
    const doc = '### A\nGET /a\n\nselected\n';
    const from = doc.indexOf('selected');
    expect(apply(doc, from, from + 'selected'.length).text).toBe(`### A\nGET /a\n\n${converted}`);
  });
});
