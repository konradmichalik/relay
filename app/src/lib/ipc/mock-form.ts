// A line-based stand-in for relay-core `edit`, good enough for the mock workspace in the browser:
// one-line URLs, headers, an inline body and handlers. The lossless edits with continuation lines,
// CRLF and the re-parse check come from the core through `client.ts`.
import type { FormBody, QueryParam, ReadOnlyPart, RequestEdit, RequestEditQuery, RequestForm } from './form-contract';

const REQUEST_LINE = /^([A-Z]+)\s+(\S+?)(\s+HTTP\/[\d.]+)?$/;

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

function isComment(line: string): boolean {
  return line.startsWith('#') || line.startsWith('//');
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

function blocks(text: string): Block[] {
  const lines = text.split('\n');
  const starts = lines.flatMap((line, i) => (i === 0 || line.startsWith('###') ? [i] : []));
  return starts
    .map((start, n) => parseBlock(lines.slice(start, starts[n + 1] ?? lines.length), start))
    .filter((block): block is Block => block !== null);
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
  const block = blocks(text)[index - 1];
  return block ? formOf(block, index) : null;
}

function moved<T>(list: T[], from: number, to: number): T[] {
  const next = [...list];
  const [item] = next.splice(from, 1);
  next.splice(to, 0, item);
  return next;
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
    case 'setName': {
      const name = edit.name.trim();
      if (block.nameLine !== null) lines.splice(block.nameLine, 1, ...(name ? [`# @name ${name}`] : []));
      else if (block.title !== null) lines[0] = name ? `### ${name}` : '###';
      else if (name) lines.splice(block.requestLine, 0, `# @name ${name}`);
      return lines;
    }
    case 'setMethod': {
      const { url, version } = requestLine(block);
      lines[block.requestLine] = form.methodImplicit && edit.method === 'GET' ? url : `${edit.method.trim()} ${url}${version}`;
      return lines;
    }
    case 'setUrl':
      setUrl(block, lines, edit.url.trim());
      return lines;
    case 'setQueryParam':
    case 'addQueryParam':
    case 'removeQueryParam':
    case 'moveQueryParam': {
      const list = [...form.query];
      if (edit.kind === 'setQueryParam') list[edit.index] = { name: edit.name, value: edit.value };
      if (edit.kind === 'addQueryParam') list.push({ name: edit.name, value: edit.value });
      if (edit.kind === 'removeQueryParam') list.splice(edit.index, 1);
      setUrl(block, lines, withParams(form.url, edit.kind === 'moveQueryParam' ? moved(list, edit.from, edit.to) : list));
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
    case 'moveHeader': {
      const order = moved(block.headers, edit.from, edit.to);
      block.headers.forEach((slot, i) => (lines[slot] = block.lines[order[i]]));
      return lines;
    }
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
  }
}

function invalid(message: string): { kind: string; message: string } {
  return { kind: 'edit.invalid_value', message };
}

function check(edit: RequestEdit): void {
  const values = Object.values(edit).filter((v): v is string => typeof v === 'string' && v !== edit.kind);
  if (edit.kind !== 'setBody' && values.some((v) => /[\r\n]/.test(v))) throw invalid('the value must fit on one line');
  if ((edit.kind === 'addHeader' || edit.kind === 'setHeader') && !/^[!#$%&'*+\-.^_`|~0-9A-Za-z{}]+$/.test(edit.name.trim())) {
    throw invalid(`\`${edit.name}\` is not a valid header name`);
  }
  if (edit.kind === 'addQueryParam' && !edit.name.trim()) throw invalid('a query parameter needs a name');
  if (edit.kind === 'setBody' && /^(###|>|<\s)/m.test(edit.text)) throw invalid('a body line would be read as a separator, handler or file');
}

export function mockEditRequest(query: RequestEditQuery): { text: string } {
  const all = blocks(query.text);
  const block = all[query.index - 1];
  if (!block) throw { kind: 'edit.unknown_request', message: `the file has no request ${query.index}` };
  const form = formOf(block, query.index);
  if (!form.editable) throw { kind: 'edit.read_only', message: 'a request with errors is edited in the text' };
  if (query.edit.kind === 'setBody' && form.body.kind === 'readOnly') throw { kind: 'edit.read_only', message: 'a body with file parts is edited in the text' };
  check(query.edit);
  const lines = query.text.split('\n');
  lines.splice(block.first, block.lines.length, ...edited(block, form, query.edit));
  return { text: lines.join('\n') };
}
