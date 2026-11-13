import { Text } from '@codemirror/state';
import { describe, expect, it } from 'vitest';
import type { FileOutline, RequestOutline } from '../ipc/contract';
import {
  byteMapper,
  charToByte,
  cursorPosition,
  headAnchors,
  lintDiagnostics,
  minimalChange,
  requestAt,
  linePosition,
  requestSpans,
  revealPosition,
  visibleLines,
} from './blocks';

const source = ['@host = example.test', '', '### Login', 'POST {{host}}/login', '', 'GET {{host}}/me', ''].join('\n');
const doc = Text.of(source.split('\n'));

function request(index: number, start: number, end: number, line: number): RequestOutline {
  return { index, key: `#${index + 1}`, name: null, method: 'GET', url: '/', line, span: { start, end }, status: 'complete' };
}

function outlineOf(requests: RequestOutline[], diagnostics: FileOutline['diagnostics'] = []): FileOutline {
  return { path: '/x.http', requestCount: requests.length, diagnosticCount: diagnostics.length, requests, diagnostics, dialect: 'jetBrains' };
}

// Spans as the core reports them: the trailing newline included, ending where the next block starts.
const login = source.indexOf('### Login');
const me = source.indexOf('GET');
const outline = outlineOf([request(0, login, me, 4), request(1, me, source.length, 6)]);

describe('requestSpans with core spans', () => {
  // The core's span ends after the block's trailing newline, at the start of the next `###` line.
  const text = ['###', 'GET {{host}}/health', '', '###', 'GET {{host}}/import', ''].join('\n');
  const file = Text.of(text.split('\n'));
  const second = text.indexOf('###', 1);
  const spans = requestSpans(outlineOf([request(0, 0, second, 2), request(1, second, text.length, 5)]), file);

  it('keeps the next separator out of a block', () => {
    expect(visibleLines(file, spans[0])).toEqual({ first: 1, last: 2 });
  });

  it('puts the cursor on a separator line into the block it opens', () => {
    expect(requestAt(spans, file.line(4).from)?.index).toBe(1);
  });

  it('keeps the empty last line of the file in the last block, so ⌘↵ still sends there', () => {
    expect(requestAt(spans, file.length)?.index).toBe(1);
  });

  it('does not show the empty last line as part of the block', () => {
    expect(visibleLines(file, spans[1])).toEqual({ first: 4, last: 5 });
  });
});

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

describe('headAnchors', () => {
  const [first, second] = requestSpans(outline, doc);
  const end = (text: string, from: number): number => from + text.length;

  it('puts the chips at the end of the ### line and the route at the end of the request line', () => {
    const request = source.indexOf('POST');
    expect(headAnchors(doc, first)).toEqual({
      chips: { pos: end('### Login', login), chars: '### Login'.length },
      route: { pos: end('POST {{host}}/login', request), chars: 'POST {{host}}/login'.length },
    });
  });

  it('puts both on the request line when it is the first line of the block', () => {
    const line = { pos: end('GET {{host}}/me', me), chars: 'GET {{host}}/me'.length };
    expect(headAnchors(doc, second)).toEqual({ chips: line, route: line });
  });

  it('takes a comment as the first line like a title', () => {
    const text = Text.of(['# Sets the global token', 'POST {{host}}/auth/login']);
    const requestFrom = '# Sets the global token\n'.length;
    const span = { index: 1, from: 0, to: text.length, requestFrom, blocked: null };
    expect(headAnchors(text, span).chips).toEqual({ pos: '# Sets the global token'.length, chars: 23 });
  });

  it('moves the chips to the request line when the first line is too long to leave them room', () => {
    const title = '### Check that the API is reachable and answers within a second';
    const long = Text.of([title, 'GET {{host}}/health']);
    const requestFrom = `${title}\n`.length;
    const span = { index: 1, from: 0, to: long.length, requestFrom, blocked: null };
    const line = { pos: long.length, chars: 'GET {{host}}/health'.length };
    expect(headAnchors(long, span)).toEqual({ chips: line, route: line });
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

  it('keeps dialect hints as hints, not errors', () => {
    const text = Text.of(['GET {{$guid}}']);
    const result = lintDiagnostics(
      outlineOf([], [{ kind: 'dialect.rest_client.guid', message: 'use {{$uuid}}', line: 1, span: { start: 4, end: 13 }, severity: 'hint' }]),
      text,
    );
    expect(result).toEqual([{ from: 4, to: 13, severity: 'hint', message: 'use {{$uuid}}', source: 'dialect.rest_client.guid' }]);
  });
});

describe('minimalChange', () => {
  it('replaces only the changed middle', () => {
    expect(minimalChange('GET /a\nX: 1', 'GET /b\nX: 1')).toEqual({ from: 5, to: 6, insert: 'b' });
    expect(minimalChange('abc', 'abc')).toBeNull();
    expect(minimalChange('aa', 'aaa')).toEqual({ from: 2, to: 2, insert: 'a' });
  });
});

describe('charToByte', () => {
  it('is the inverse of byteMapper', () => {
    const text = 'ä€😀x';
    expect([0, 1, 2, 4, 5].map((pos) => charToByte(text, pos))).toEqual([0, 2, 5, 9, 10]);
    const toChar = byteMapper(text);
    expect([0, 1, 2, 4, 5].every((pos) => toChar(charToByte(text, pos)) === pos)).toBe(true);
    expect(charToByte(text, 99)).toBe(10);
  });
});

describe('cursorPosition', () => {
  it('counts 1-based lines and character columns', () => {
    const text = Text.of(['GET /', 'X: 😀ü|']);
    expect(cursorPosition(text, 0)).toEqual({ line: 1, column: 1 });
    expect(cursorPosition(text, 5)).toEqual({ line: 1, column: 6 });
    // The emoji is two UTF-16 units but one column.
    expect(cursorPosition(text, text.line(2).from + 'X: 😀ü'.length)).toEqual({ line: 2, column: 6 });
  });
});

describe('revealPosition', () => {
  it('is the start of the request line', () => {
    const spans = requestSpans(outline, doc);
    expect(revealPosition(spans, 0)).toBe(source.indexOf('POST'));
    expect(revealPosition(spans, 1)).toBe(me);
    expect(revealPosition(spans, 7)).toBeNull();
  });
});

describe('linePosition', () => {
  it('is the start of a 1-based line once the text is loaded, clamped to the last line', () => {
    expect(linePosition(doc, 4, true)).toBe(source.indexOf('POST'));
    expect(linePosition(doc, 99, true)).toBe(source.length);
    expect(linePosition(doc, 4, false)).toBeNull();
  });
});
