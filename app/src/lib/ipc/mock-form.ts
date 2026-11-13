// A line-based stand-in for relay-core `edit`, enough to show the form in the browser: one-line
// URLs, headers, an inline body and handlers, without the core's validation. Renaming and
// reordering are `edit.unsupported`; the real edits come from the core through `client.ts`.
import type { FormBody, QueryParam, ReadOnlyPart, RequestEdit, RequestEditQuery, RequestForm } from './form-contract';
import { isComment, mockRequests, REQUEST_LINE } from './mock-outline';

interface Block {
  lines: string[];
  /** Index of the first line in the file. */
  first: number;
  title: number | null;
  nameLine: number | null;
  requestLine: number;
  headers: number[];
  body: number[];
  readOnly: ReadOnlyPart[];
  invalid: boolean;
}

function parseBlock(lines: string[], first: number): Block | null {
  const block: Block = { lines, first, title: null, nameLine: null, requestLine: -1, headers: [], body: [], readOnly: [], invalid: false };
  let i = 0;
  if (lines[0]?.startsWith('###')) {
    block.title = lines[0].slice(3).trim() ? 0 : null;
    i = 1;
  }
  for (; i < lines.length; i++) {
    const line = lines[i].trim();
    if (/^(#|\/\/)\s*@name\b/.test(line)) block.nameLine = i;
    if (line === '' || isComment(line) || line.startsWith('@') || line.startsWith('<')) continue;
    block.requestLine = i;
    break;
  }
  if (block.requestLine < 0) return null;
  i = block.requestLine + 1;
  for (; i < lines.length && lines[i].trim() !== '' && !lines[i].startsWith('>'); i++) {
    if (isComment(lines[i])) continue;
    if (lines[i].includes(':')) block.headers.push(i);
    else block.invalid = true;
  }
  if (lines[i]?.trim() === '') i++;
  for (; i < lines.length && !lines[i].startsWith('>'); i++) block.body.push(i);
  while (block.body.length > 0 && lines[block.body[block.body.length - 1]].trim() === '') block.body.pop();
  while (block.body.length > 0 && lines[block.body[0]].trim() === '') block.body.shift();
  for (; i < lines.length; i++) {
    if (!lines[i].startsWith('>')) continue;
    const start = i;
    while (lines[i].includes('{%') && !lines[i].includes('%}') && i + 1 < lines.length) i++;
    const kind = lines[start].startsWith('>>') ? 'responseRedirect' : 'responseHandler';
    block.readOnly.push({ kind, text: lines.slice(start, i + 1).join('\n'), line: first + start + 1 });
  }
  return block;
}

function blockAt(text: string, index: number): Block | null {
  const request = mockRequests(text).requests[index - 1];
  if (!request) return null;
  const [first, end] = request.lines;
  return parseBlock(text.split('\n').slice(first, end), first);
}

function params(url: string): QueryParam[] {
  const query = url.split('#')[0].split('?')[1];
  if (query === undefined || query === '') return [];
  return query.split('&').map((raw) => {
    const at = raw.indexOf('=');
    return at < 0 ? { name: raw, value: null } : { name: raw.slice(0, at), value: raw.slice(at + 1) };
  });
}

function withParams(url: string, list: QueryParam[]): string {
  const hash = url.indexOf('#');
  const fragment = hash < 0 ? '' : url.slice(hash);
  const base = url.slice(0, hash < 0 ? url.length : hash).split('?')[0];
  const query = list.map((p) => (p.value === null ? p.name : `${p.name}=${p.value}`)).join('&');
  return query ? `${base}?${query}${fragment}` : `${base}${fragment}`;
}

function requestLine(block: Block): { method: string; implicit: boolean; url: string; version: string } {
  const line = block.lines[block.requestLine].trim();
  const match = REQUEST_LINE.exec(line);
  return match ? { method: match[1], implicit: false, url: match[2], version: match[3] ?? '' } : { method: 'GET', implicit: true, url: line, version: '' };
}

function formOf(block: Block, position: number): RequestForm {
  const { method, implicit, url } = requestLine(block);
  const nameLine = block.nameLine === null ? null : block.lines[block.nameLine].replace(/^.*@name\s*=?\s*/, '').trim();
  const bodyText = block.body.map((i) => block.lines[i]).join('\n');
  const body: FormBody =
    block.body.length === 0 ? { kind: 'none' } : /^<\s/m.test(bodyText) ? { kind: 'readOnly', text: bodyText, line: block.first + block.body[0] + 1 } : { kind: 'text', text: bodyText };
  const name = nameLine ?? (block.title === null ? null : block.lines[0].slice(3).trim());
  return {
    position,
    key: name ?? `#${position}`,
    name,
    method,
    methodImplicit: implicit,
    url,
    query: params(url),
    headers: block.headers.map((i) => {
      const line = block.lines[i];
      const at = line.indexOf(':');
      return { name: line.slice(0, at).trim(), value: line.slice(at + 1).trim() };
    }),
    body,
    readOnly: block.readOnly,
    editable: !block.invalid,
  };
}

export function mockRequestForm(text: string, index: number): RequestForm | null {
  const block = blockAt(text, index);
  return block ? formOf(block, index) : null;
}

function headerLine(name: string, value: string): string {
  return value.trim() ? `${name.trim()}: ${value.trim()}` : `${name.trim()}:`;
}

function setUrl(block: Block, lines: string[], url: string): void {
  const { method, implicit, version } = requestLine(block);
  lines[block.requestLine] = implicit ? url : `${method} ${url}${version}`;
}

/** The block's lines after `edit`; throws `{ kind, message }` like the Tauri client rejects. */
function edited(block: Block, form: RequestForm, edit: RequestEdit): string[] {
  const lines = [...block.lines];
  const afterHead = (block.headers.at(-1) ?? block.requestLine) + 1;
  switch (edit.kind) {
    case 'setMethod': {
      const { url, version } = requestLine(block);
      lines[block.requestLine] = `${edit.method.trim()} ${url}${version}`;
      return lines;
    }
    case 'setUrl':
      setUrl(block, lines, edit.url.trim());
      return lines;
    case 'setQueryParam':
    case 'addQueryParam':
    case 'removeQueryParam': {
      const list = [...form.query];
      if (edit.kind === 'setQueryParam') list[edit.index] = { name: edit.name, value: edit.value };
      if (edit.kind === 'addQueryParam') list.push({ name: edit.name, value: edit.value });
      if (edit.kind === 'removeQueryParam') list.splice(edit.index, 1);
      setUrl(block, lines, withParams(form.url, list));
      return lines;
    }
    case 'setHeader':
      lines[block.headers[edit.index]] = headerLine(edit.name, edit.value);
      return lines;
    case 'addHeader':
      lines.splice(afterHead, 0, headerLine(edit.name, edit.value));
      return lines;
    case 'removeHeader':
      lines.splice(block.headers[edit.index], 1);
      return lines;
    case 'setBody': {
      const text = edit.text.replace(/^\s*\n|\s+$/g, '');
      if (block.body.length > 0) {
        const from = text ? block.body[0] : afterHead;
        lines.splice(from, block.body[block.body.length - 1] + 1 - from, ...(text ? text.split('\n') : []));
      } else if (text) {
        const blank = lines[afterHead]?.trim() === '';
        lines.splice(blank ? afterHead + 1 : afterHead, 0, ...(blank ? [] : ['']), ...text.split('\n'), ...(blank ? [''] : []));
      }
      return lines;
    }
    default:
      throw { kind: 'edit.unsupported', message: 'the browser mock does not make this edit; change it in the text' };
  }
}

export function mockEditRequest(query: RequestEditQuery): { text: string } {
  const block = blockAt(query.text, query.index);
  if (!block) throw { kind: 'edit.unknown_request', message: `the file has no request ${query.index}` };
  const form = formOf(block, query.index);
  if (!form.editable) throw { kind: 'edit.read_only', message: 'a request with errors is edited in the text' };
  if (query.edit.kind === 'setBody' && form.body.kind === 'readOnly') throw { kind: 'edit.read_only', message: 'a body with file parts is edited in the text' };
  const lines = query.text.split('\n');
  lines.splice(block.first, block.lines.length, ...edited(block, form, query.edit));
  return { text: lines.join('\n') };
}
