// A small stand-in for the core parser, only good enough for the mock workspace: `###` blocks,
// `# @name`, `# @no-log`, the request line, headers without a colon and unclosed handlers. The
// real outline comes from relay-core through `client.ts`.
import type { Diagnostic, Dialect, FileOutline, RequestOutline } from './contract';

/** Method, URL and the optional ` HTTP/x` suffix of a request line. */
export const REQUEST_LINE = /^(GET|POST|PUT|PATCH|DELETE|HEAD|OPTIONS|TRACE|CONNECT)\s+(\S.*?)(\s+HTTP\/[\d.]+)?$/;

interface Line {
  text: string;
  start: number;
  end: number;
  number: number;
}

export interface MockRequest extends RequestOutline {
  noLog: boolean;
  /** Text of the whole block. */
  block: string;
  /** The block's lines in `text.split('\n')`: first index and the index after the last. */
  lines: [number, number];
}

function lines(text: string): Line[] {
  const out: Line[] = [];
  let start = 0;
  text.split('\n').forEach((line, i) => {
    const end = start + new TextEncoder().encode(line).length;
    out.push({ text: line.replace(/\r$/, ''), start, end, number: i + 1 });
    start = end + 1;
  });
  return out;
}

function blocks(all: Line[]): Line[][] {
  const result: Line[][] = [[]];
  for (const line of all) {
    if (line.text.startsWith('###') && result[result.length - 1].length > 0) {
      result.push([]);
    }
    result[result.length - 1].push(line);
  }
  return result;
}

export function isComment(text: string): boolean {
  return text.startsWith('#') || text.startsWith('//');
}

function diagnostic(kind: string, message: string, line: Line): Diagnostic {
  return { kind, message, line: line.number, span: { start: line.start, end: line.end }, severity: 'error' };
}

function parseBlock(block: Line[], index: number, text: string, diagnostics: Diagnostic[]): MockRequest | null {
  const title = block[0].text.startsWith('###') ? block[0].text.slice(3).trim() || null : null;
  let name: string | null = null;
  let noLog = false;
  let requestLine: Line | null = null;
  let method = 'GET';
  let url = '';
  let inHeaders = false;
  let incomplete = false;
  for (const line of block) {
    const trimmed = line.text.trim();
    if (requestLine === null) {
      const directive = /^(#|\/\/)\s*@(\S+)\s*(.*)$/.exec(trimmed);
      if (directive?.[2] === 'name') name = directive[3] || null;
      if (directive?.[2] === 'no-log') noLog = true;
      if (trimmed === '' || isComment(trimmed) || trimmed.startsWith('@')) continue;
      const match = REQUEST_LINE.exec(trimmed);
      requestLine = line;
      [method, url] = match ? [match[1], match[2]] : ['GET', trimmed];
      inHeaders = true;
      continue;
    }
    if (inHeaders && trimmed === '') inHeaders = false;
    if (inHeaders && !isComment(trimmed) && !trimmed.includes(':') && !trimmed.startsWith('?') && !trimmed.startsWith('&')) {
      diagnostics.push(diagnostic('parse.header_missing_colon', `header \`${trimmed}\` has no colon`, line));
      incomplete = true;
    }
  }
  const first = block[0];
  const last = block[block.length - 1];
  const blockText = text.slice(first.start, Math.min(text.length, last.end + 1));
  if (blockText.includes('{%') && !blockText.includes('%}')) {
    diagnostics.push(diagnostic('parse.unclosed_handler', 'handler is not closed with `%}`', last));
    incomplete = true;
  }
  if (requestLine === null) return null;
  return {
    index,
    key: name ?? title ?? `#${index}`,
    name: name ?? title,
    method,
    url,
    line: requestLine.number,
    span: { start: first.start, end: Math.min(text.length, last.end + 1) },
    status: incomplete ? 'incomplete' : 'complete',
    noLog,
    block: blockText,
    lines: [first.number - 1, last.number],
  };
}

export function mockRequests(text: string): { requests: MockRequest[]; diagnostics: Diagnostic[] } {
  const diagnostics: Diagnostic[] = [];
  const requests: MockRequest[] = [];
  for (const block of blocks(lines(text))) {
    const request = parseBlock(block, requests.length + 1, text, diagnostics);
    if (request) requests.push(request);
  }
  return { requests, diagnostics };
}

// A few dialect signals of relay-core's `dialect` module, enough to show hints in the browser.
const DIALECT_SIGNALS: { pattern: RegExp; kind: string; origin: 'restClient' | 'httpYac'; severity: Diagnostic['severity']; message: string }[] = [
  { pattern: /\{\{\$guid\}\}/, kind: 'dialect.rest_client.guid', origin: 'restClient', severity: 'hint', message: '`{{$guid}}` is VS Code REST Client syntax; IntelliJ and ijhttp do not know it and relay reports it unsupported. Use `{{$uuid}}` or `{{$random.uuid}}`, which all three generate' },
  { pattern: /\{\{\w[\w-]*\.response\.(body|headers)[^}]*\}\}/, kind: 'dialect.rest_client.request_variable', origin: 'restClient', severity: 'hint', message: 'This reads a response the way VS Code REST Client does; IntelliJ and ijhttp send it literally and relay reports it missing. Store the value with `client.global.set` in the response handler of that request' },
  { pattern: /^\s*(#|\/\/)\s*@note\b.*/, kind: 'dialect.rest_client.note', origin: 'restClient', severity: 'hint', message: 'VS Code REST Client asks for confirmation before sending; IntelliJ, ijhttp and relay send the request without asking (relay asks only before runs against a production environment)' },
  { pattern: /^\s*\?\?.*/, kind: 'dialect.httpyac.assertion', origin: 'httpYac', severity: 'warning', message: 'httpYac checks `??` lines; IntelliJ, ijhttp and relay send them as part of the body. Write the check in a response handler with `client.test`' },
];

function dialectHints(text: string): { hints: Diagnostic[]; dialect: Dialect } {
  const hints: Diagnostic[] = [];
  const origins = new Set<string>();
  for (const line of lines(text)) {
    for (const signal of DIALECT_SIGNALS) {
      const match = signal.pattern.exec(line.text);
      if (!match) continue;
      const before = new TextEncoder().encode(line.text.slice(0, match.index)).length;
      const start = line.start + before + (match[0].length - match[0].trimStart().length);
      const end = line.start + before + new TextEncoder().encode(match[0].trimEnd()).length;
      hints.push({ kind: signal.kind, message: signal.message, line: line.number, span: { start, end }, severity: signal.severity });
      origins.add(signal.origin);
    }
  }
  const dialect: Dialect = origins.size === 2 ? 'mixed' : origins.has('httpYac') ? 'httpYac' : origins.has('restClient') ? 'restClient' : 'jetBrains';
  return { hints, dialect };
}

export function mockOutline(path: string, text: string): FileOutline {
  const { requests, diagnostics: parse } = mockRequests(text);
  const { hints, dialect } = dialectHints(text);
  const diagnostics = [...parse, ...hints].sort((a, b) => a.span.start - b.span.start);
  return {
    path,
    requestCount: requests.length,
    diagnosticCount: diagnostics.length,
    requests: requests.map(({ noLog: _noLog, block: _block, lines: _lines, ...outline }) => outline),
    diagnostics,
    dialect,
  };
}
