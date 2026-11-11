// External tokenizer for the .http grammar. The rules mirror
// crates/relay-core/src/syntax (lexer.rs, prelude.rs, request_line.rs,
// body.rs, handler.rs); the comments name the Rust function a rule follows.
//
// Which tokens are valid depends on where a line sits in a request block, so
// every decision asks the parse stack (`stack.canShift`) first and the line
// content second. The tokenizer is contextual for that reason.

import { ExternalTokenizer, type InputStream, type Stack } from '@lezer/lr';
import * as T from './parser.terms.js';

const NEWLINE = 10;
const CR = 13;
const SPACE = 32;
const TAB = 9;
const BOM = 0xfeff;

// request_line.rs KNOWN_METHODS: a lone uppercase word is a method only if
// it is one of these; otherwise it is the URL of an implicit GET.
const KNOWN_METHODS = new Set([
  'GET', 'POST', 'PUT', 'PATCH', 'DELETE', 'HEAD', 'OPTIONS', 'TRACE', 'CONNECT',
  'WEBSOCKET', 'GRAPHQL', 'GRPC',
]);

// Tiers by effect (concept §6.4). Writing methods match production.rs
// WRITING_METHODS; everything else, including unknown methods, reads.
const WRITE_METHODS = new Set(['POST', 'PUT', 'PATCH']);
const DESTRUCTIVE_METHODS = new Set(['DELETE']);

// prelude.rs parse_comment: only these words turn a comment into a directive.
const DIRECTIVE = /^(#+|\/\/)\s*@(name|no-redirect|no-log|no-cookie-jar|no-auto-encoding|timeout|connection-timeout)(?=[\s=]|$)/;
const HEADER_LINE = /^[!#$%&'*+.^_`|~0-9A-Za-z-]+\s*:/;
const BOUNDARY_LINE = /^--\S+\s*$/;
const HTTP_VERSION = /^HTTP\/\S+\s*$/;
const TRAILING_VERSION = /\s+HTTP\/\S+\s*$/;

const isSpace = (ch: number): boolean => ch === SPACE || ch === TAB || ch === CR;

/** Length of URL text, which stops before a trailing `HTTP/x` (request_line.rs split_version). */
function urlTextLength(line: string): number {
  const version = TRAILING_VERSION.exec(line);
  return inlineTextLength(version ? line.slice(0, version.index) : line);
}

/** Text from `offset` (relative to the stream position) to the end of its line. */
function lineFrom(input: InputStream, offset = 0): string {
  let text = '';
  for (let i = offset; ; i++) {
    const ch = input.peek(i);
    if (ch < 0 || ch === NEWLINE) break;
    text += String.fromCharCode(ch);
  }
  return text.endsWith('\r') ? text.slice(0, -1) : text;
}

/** Text between the start of the current line and the stream position. */
function lineBefore(input: InputStream): string {
  let text = '';
  for (let i = -1; ; i--) {
    const ch = input.peek(i);
    if (ch < 0 || ch === NEWLINE) break;
    text = String.fromCharCode(ch) + text;
  }
  return text;
}

const trimEndLength = (text: string): number => text.trimEnd().length;

/** End of a variable reference `{{...}}` starting at `index`, or -1. */
function variableEnd(text: string, index: number): number {
  if (!text.startsWith('{{', index)) return -1;
  const close = text.indexOf('}}', index + 2);
  return close < 0 ? -1 : close + 2;
}

/**
 * Length of inline text up to the next closed `{{variable}}` or the end of
 * the line. Trailing whitespace is left to the skip token. An unclosed `{{`
 * stays text, which keeps a half-typed variable from breaking the line.
 */
function inlineTextLength(text: string): number {
  for (let i = 0; i < text.length; i++) {
    if (variableEnd(text, i) > 0) return i;
  }
  return trimEndLength(text);
}

// lexer.rs is_left_reference: `<` followed by whitespace, `{%` or nothing.
const isLeftReference = (line: string): boolean =>
  /^<(\s|\{%|$)/.test(line);

/** Lines that end a body: handlers, separators, file includes, boundaries. */
function endsBody(line: string): boolean {
  return line.startsWith('>') || line.startsWith('###') || isLeftReference(line)
    || /^<@(\s|$)/.test(line) || BOUNDARY_LINE.test(line);
}

/**
 * Body text from the stream position up to the next variable or the next
 * line that ends the body. Blank lines inside the body belong to it,
 * trailing blank lines do not.
 */
function bodyTextLength(input: InputStream): number {
  let end = 0;
  let line = lineFrom(input);
  let col = 0;
  for (let i = 0; ; i++, col++) {
    const ch = input.peek(i);
    if (ch < 0) return end;
    if (ch === NEWLINE) {
      line = lineFrom(input, i + 1);
      if (endsBody(line)) return end;
      col = -1;
      continue;
    }
    if (variableEnd(line, col) > 0) return i;
    if (!isSpace(ch)) end = i + 1;
  }
}

/**
 * Script code after `{%` up to `%}`. handler.rs find_close searches only
 * the current block, so a `###` line ends an unclosed script.
 */
function scriptCodeLength(input: InputStream): number {
  for (let i = 0; ; i++) {
    const ch = input.peek(i);
    if (ch < 0) return i;
    if (ch === 37 && input.peek(i + 1) === 125) return i;
    if (ch === NEWLINE && input.peek(i + 1) === 35 && input.peek(i + 2) === 35 && input.peek(i + 3) === 35) {
      return i + 1;
    }
  }
}

function methodTerm(word: string): number {
  if (DESTRUCTIVE_METHODS.has(word)) return T.DestructiveMethod;
  if (WRITE_METHODS.has(word)) return T.WriteMethod;
  return T.ReadMethod;
}

/** Tokens at the first non-blank character of a line. */
function lineHead(input: InputStream, stack: Stack, line: string, col0: boolean): boolean {
  const can = (term: number) => stack.canShift(term);
  const accept = (term: number, length: number) => {
    input.acceptToken(term, length);
    return true;
  };

  // block.rs parse_tail and handler.rs parse_redirect: column 0 only.
  if (col0 && line.startsWith('>')) {
    if (line.startsWith('>>') && can(T.RedirectMark)) {
      return accept(T.RedirectMark, line.startsWith('>>!') ? 3 : 2);
    }
    if (can(T.ResponseMark)) return accept(T.ResponseMark, 1);
  }
  // `<> file` (response reference) is an ijhttp form relay-core does not
  // parse yet. Where a body may start, relay-core reads it as body text.
  if (col0 && line.startsWith('<>') && can(T.ReferenceMark) && !can(T.BodyText)) {
    return accept(T.ReferenceMark, 2);
  }
  if (col0 && isLeftReference(line)) {
    if (can(T.IncludeMark)) return accept(T.IncludeMark, 1);
    if (can(T.PreRequestMark)) return accept(T.PreRequestMark, 1);
  }
  if (col0 && /^<@(\s|$)/.test(line) && can(T.IncludeMark)) return accept(T.IncludeMark, 2);

  // body.rs: everything up to the first `>` line is body, comments included.
  if (can(T.BodyText)) {
    // Part headers right after a multipart boundary.
    if (can(T.HeaderName) && HEADER_LINE.test(line)) {
      return accept(T.HeaderName, trimEndLength(line.slice(0, line.indexOf(':'))));
    }
    if (col0 && BOUNDARY_LINE.test(line) && can(T.MultipartBoundary)) {
      return accept(T.MultipartBoundary, trimEndLength(line));
    }
    if (variableEnd(line, 0) > 0) return false;
    const length = bodyTextLength(input);
    return length > 0 && accept(T.BodyText, length);
  }

  if (line.startsWith('#') || line.startsWith('//')) {
    const directive = can(T.DirectiveMark) ? DIRECTIVE.exec(line) : null;
    if (directive) return accept(T.DirectiveMark, directive[1].length);
    if (can(T.LineComment)) return accept(T.LineComment, trimEndLength(line));
  }

  // prelude.rs parse_variable: `@name = value` in column 0.
  if (col0 && line.startsWith('@') && can(T.VariableDefinitionName)) {
    const end = line.search(/[\s=]/);
    return accept(T.VariableDefinitionName, end < 0 ? line.length : end);
  }

  // request_line.rs parse_request_line: an uppercase first word is the
  // method if more follows or it is a known method; else implicit GET.
  if (can(T.ReadMethod)) {
    const word = line.split(/\s/, 1)[0];
    const hasMore = word.length < trimEndLength(line);
    if (/^[A-Z]+$/.test(word) && (hasMore || KNOWN_METHODS.has(word))) {
      return accept(methodTerm(word), word.length);
    }
    return false;
  }

  if (can(T.HeaderName)) {
    const colon = line.indexOf(':');
    const name = colon < 0 ? line : line.slice(0, colon);
    const length = trimEndLength(name);
    if (length > 0) return accept(T.HeaderName, length);
  }

  if (can(T.Invalid)) return accept(T.Invalid, trimEndLength(line));
  return false;
}

/** Tokens after the first one on a line, or a line head no line rule took. */
function midLine(input: InputStream, stack: Stack, line: string, head: boolean): void {
  const can = (term: number) => stack.canShift(term);
  const next = input.next;

  if (next === 61 && can(T.equals)) {
    input.acceptToken(T.equals, 1);
    return;
  }

  // Rest-of-line values. They come first because the grammar does not see
  // line ends, so a request could start here too; `head` keeps them from
  // swallowing the next line.
  if (!head) {
    if (can(T.RequestName) && /@name\b/.test(lineBefore(input))) {
      input.acceptToken(T.RequestName, trimEndLength(line));
      return;
    }
    for (const term of [T.RequestTitle, T.DirectiveValue]) {
      if (can(term)) {
        input.acceptToken(term, trimEndLength(line));
        return;
      }
    }
  }

  const varEnd = variableEnd(line, 0);
  if (varEnd > 0 && can(T.Variable)) {
    input.acceptToken(T.Variable, varEnd);
    return;
  }
  if (next === 58 && can(T.colon)) {
    input.acceptToken(T.colon, 1);
    return;
  }
  if (line.startsWith('{%') && can(T.ScriptOpen)) {
    input.acceptToken(T.ScriptOpen, 2);
    return;
  }
  if (next === 64 && can(T.DirectiveName)) {
    const end = line.search(/[\s=]/);
    input.acceptToken(T.DirectiveName, end < 0 ? line.length : end);
    return;
  }
  if (can(T.HttpVersion) && HTTP_VERSION.test(line) && isSpace(input.peek(-1))) {
    input.acceptToken(T.HttpVersion, trimEndLength(line));
    return;
  }
  if (can(T.UrlText)) {
    const length = urlTextLength(line);
    if (length > 0) input.acceptToken(T.UrlText, length);
    return;
  }
  for (const term of [T.HeaderValueText, T.ValueText, T.PathText]) {
    if (can(term)) {
      const length = inlineTextLength(line);
      if (length > 0) input.acceptToken(term, length);
      return;
    }
  }
  if (can(T.BodyText)) {
    const length = bodyTextLength(input);
    if (length > 0) input.acceptToken(T.BodyText, length);
    return;
  }
}

export const httpTokens = new ExternalTokenizer((input, stack) => {
  const next = input.next;
  const can = (term: number) => stack.canShift(term);

  // A script runs across lines and is opaque to every other rule.
  if (can(T.ScriptCode) || can(T.ScriptClose)) {
    if (next === 37 && input.peek(1) === 125 && can(T.ScriptClose)) {
      input.acceptToken(T.ScriptClose, 2);
      return;
    }
    const length = can(T.ScriptCode) ? scriptCodeLength(input) : 0;
    if (length > 0) {
      input.acceptToken(T.ScriptCode, length);
      return;
    }
  }

  // lexer.rs bom_len: a leading byte order mark is not part of the first line.
  if (next === BOM && input.pos === 0) {
    input.acceptToken(T.space, 1);
    return;
  }

  const before = lineBefore(input);
  const line = lineFrom(input);
  const atLineStart = before === '' || (before === '\uFEFF' && input.pos === 1);

  if (atLineStart && next >= 0) {
    // lexer.rs is_separator: `###` in column 0 splits blocks everywhere.
    if (line.startsWith('###') && can(T.SeparatorMark)) {
      input.acceptToken(T.SeparatorMark, /^#+/.exec(line)![0].length);
      return;
    }
    if (line.trim() === '' && can(T.HeaderEnd)) {
      // The blank line that ends the headers, newline included.
      const terminator = input.peek(line.length);
      const length = line.length + (terminator === CR ? 2 : terminator === NEWLINE ? 1 : 0);
      if (length > 0) {
        input.acceptToken(T.HeaderEnd, length);
        return;
      }
    }
    // lexer.rs is_continuation: an indented line right after the request line.
    if (isSpace(next) && line.trim() !== '' && can(T.UrlText)) {
      const length = urlTextLength(line);
      if (length > 0) {
        input.acceptToken(T.UrlText, length);
        return;
      }
    }
  }

  const crlf = next === CR && input.peek(1) === NEWLINE;
  if (next < 0 || next === NEWLINE || crlf) {
    // lineEnd is zero-length, so it also closes the last line of the file.
    if (can(T.lineEnd)) {
      input.acceptToken(T.lineEnd);
      return;
    }
    if (next >= 0) input.acceptToken(T.newline, crlf ? 2 : 1);
    return;
  }
  if (isSpace(next)) {
    let length = 1;
    while (isSpace(input.peek(length)) && !(input.peek(length) === CR && input.peek(length + 1) === NEWLINE)) {
      length++;
    }
    input.acceptToken(T.space, length);
    return;
  }

  const head = before.trim() === '';
  if (head && lineHead(input, stack, line, atLineStart)) return;
  midLine(input, stack, line, head);
}, { contextual: true });
