// A small stand-in for the core parser, only good enough for the mock workspace: `###` blocks,
// `# @name`, `# @no-log`, the request line, headers without a colon and unclosed handlers. The
// real outline comes from relay-core through `client.ts`.
import type { Diagnostic, FileOutline, RequestOutline } from './contract';

const METHODS = /^(GET|POST|PUT|PATCH|DELETE|HEAD|OPTIONS|TRACE|CONNECT)\s+(\S.*?)(\s+HTTP\/[\d.]+)?$/;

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

function isComment(text: string): boolean {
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
      const match = METHODS.exec(trimmed);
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

export function mockOutline(path: string, text: string): FileOutline {
  const { requests, diagnostics } = mockRequests(text);
  return {
    path,
    requestCount: requests.length,
    diagnosticCount: diagnostics.length,
    requests: requests.map(({ noLog: _noLog, block: _block, ...outline }) => outline),
    diagnostics,
  };
}
