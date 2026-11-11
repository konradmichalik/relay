import { Text } from '@codemirror/state';
import { describe, expect, it } from 'vitest';
import type { FileOutline, RequestOutline } from '../ipc/contract';
import { byteMapper, chipAnchor, lintDiagnostics, minimalChange, requestAt, requestSpans } from './blocks';

const source = ['@host = example.test', '', '### Login', 'POST {{host}}/login', '', 'GET {{host}}/me', ''].join('\n');
const doc = Text.of(source.split('\n'));

function request(index: number, start: number, end: number, line: number): RequestOutline {
  return { index, key: `#${index + 1}`, name: null, method: 'GET', url: '/', line, span: { start, end }, status: 'complete' };
}

function outlineOf(requests: RequestOutline[], diagnostics: FileOutline['diagnostics'] = []): FileOutline {
  return { path: '/x.http', requestCount: requests.length, diagnosticCount: diagnostics.length, requests, diagnostics };
}

// Spans as the core reports them: from the block's first line to the end of its last, newline excluded.
const login = source.indexOf('### Login');
const me = source.indexOf('GET');
const outline = outlineOf([request(0, login, me - 1, 4), request(1, me, source.length - 1, 6)]);

describe('byteMapper', () => {
  it('maps UTF-8 byte offsets to UTF-16 offsets', () => {
    const toChar = byteMapper('ä€😀x');
    expect([0, 2, 5, 9, 10].map(toChar)).toEqual([0, 1, 2, 4, 5]);
    expect(toChar(99)).toBe(5);
  });
});

describe('requestAt', () => {
  const spans = requestSpans(outline, doc);

  it('picks the block under the cursor, both ends included', () => {
    expect(requestAt(spans, login)?.index).toBe(0);
    expect(requestAt(spans, me - 1)?.index).toBe(0);
    expect(requestAt(spans, me + 3)?.index).toBe(1);
  });

  it('finds nothing in the prelude', () => {
    expect(requestAt(spans, 3)).toBeNull();
  });
});

describe('chipAnchor', () => {
  const [first, second] = requestSpans(outline, doc);

  it('sits after the ### line', () => {
    expect(chipAnchor(doc, first)).toEqual({ pos: login + '### Login'.length, placement: 'afterSeparator' });
  });

  it('sits above the request line without a separator', () => {
    expect(chipAnchor(doc, second)).toEqual({ pos: me, placement: 'aboveRequest' });
  });
});

describe('lintDiagnostics', () => {
  it('maps byte spans and severities', () => {
    const text = Text.of(['# ü', 'GET {{x}}']);
    const start = '# ü\nGET '.length + 1;
    const result = lintDiagnostics(
      outlineOf([], [{ kind: 'unknownVariable', message: 'x is not defined', line: 2, span: { start, end: start + 5 }, severity: 'warning' }]),
      text,
    );
    expect(result).toEqual([{ from: 8, to: 13, severity: 'warning', message: 'x is not defined', source: 'unknownVariable' }]);
  });
});

describe('minimalChange', () => {
  it('replaces only the changed middle', () => {
    expect(minimalChange('GET /a\nX: 1', 'GET /b\nX: 1')).toEqual({ from: 5, to: 6, insert: 'b' });
    expect(minimalChange('abc', 'abc')).toBeNull();
    expect(minimalChange('aa', 'aaa')).toEqual({ from: 2, to: 2, insert: 'a' });
  });
});
