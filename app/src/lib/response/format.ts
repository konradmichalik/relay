// Turns body bytes into what the views render. Every function stops at a cap so a body of many
// megabytes never blocks the UI (concept §6.7, large responses: show the first 256 KB).

/** Characters of text, JSON or XML output rendered at most outside the code view (raw tab). */
export const DISPLAY_LIMIT = 256 * 1024;
/** Characters the code view (CodeView.svelte) holds; it renders only the visible lines. */
export const CODE_VIEW_LIMIT = 2 * 1024 * 1024;
/** Bytes rendered in the hex view at most. */
export const HEX_LIMIT = 64 * 1024;
/** Bytes decoded and validated with `JSON.parse` at most; larger bodies are formatted unvalidated. */
export const VALIDATE_LIMIT = 2 * 1024 * 1024;

export interface Capped<T> {
  value: T;
  truncated: boolean;
}

export function decodeText(bytes: Uint8Array, limit = DISPLAY_LIMIT): Capped<string> {
  // `stream` drops a multi-byte character cut at the cap instead of showing a replacement glyph.
  const text = new TextDecoder().decode(bytes.subarray(0, limit), { stream: bytes.length > limit });
  return { value: text, truncated: bytes.length > limit };
}

export type JsonTokenKind = 'key' | 'string' | 'number' | 'literal' | 'plain';

export interface JsonSegment {
  kind: JsonTokenKind;
  text: string;
}

const JSON_TOKEN = /\s*("(?:[^"\\]|\\.)*"|[{}[\],:]|-?\d+(?:\.\d+)?(?:[eE][+-]?\d+)?|true|false|null)/y;

/**
 * Pretty-prints JSON by re-indenting its tokens instead of `JSON.parse` + `stringify`, which would
 * reorder integer-like keys and round large numbers. `complete` is false when `text` is only the
 * start of the body; it is then not validated. Returns `null` when the text is not JSON.
 */
export function formatJson(text: string, complete: boolean, limit = DISPLAY_LIMIT): Capped<JsonSegment[]> | null {
  if (complete && !isValidJson(text)) {
    return null;
  }
  const segments: JsonSegment[] = [];
  const containers: ('{' | '[')[] = [];
  let length = 0;
  let expectKey = false;
  let position = 0;

  const push = (kind: JsonTokenKind, value: string): void => {
    const last = segments.at(-1);
    if (kind === 'plain' && last?.kind === 'plain') {
      segments[segments.length - 1] = { kind, text: last.text + value };
    } else {
      segments.push({ kind, text: value });
    }
    length += value.length;
  };
  const newline = (): void => push('plain', '\n' + '  '.repeat(containers.length));
  const next = (): string | null => {
    JSON_TOKEN.lastIndex = position;
    const match = JSON_TOKEN.exec(text);
    if (!match) {
      return null;
    }
    position = JSON_TOKEN.lastIndex;
    return match[1];
  };

  for (let token = next(); token !== null; token = next()) {
    if (length > limit) {
      return { value: segments, truncated: true };
    }
    if (token === '{' || token === '[') {
      const close = token === '{' ? '}' : ']';
      const start = position;
      if (next() === close) {
        push('plain', token + close);
        continue;
      }
      position = start;
      push('plain', token);
      containers.push(token);
      expectKey = token === '{';
      newline();
    } else if (token === '}' || token === ']') {
      containers.pop();
      newline();
      push('plain', token);
    } else if (token === ',') {
      push('plain', ',');
      newline();
      expectKey = containers.at(-1) === '{';
    } else if (token === ':') {
      push('plain', ': ');
    } else if (token.startsWith('"')) {
      push(expectKey ? 'key' : 'string', readable(token));
      expectKey = false;
    } else {
      push(/^[-\d]/.test(token) ? 'number' : 'literal', token);
    }
  }
  return { value: segments, truncated: !complete };
}

// Every escape is consumed in order, so `\\u00fc` (an escaped backslash) is never read as `\u00fc`.
const UNICODE_ESCAPE = /\\u(d[89ab][0-9a-f]{2})\\u(d[c-f][0-9a-f]{2})|\\u([0-9a-f]{4})|\\./gi;

/**
 * Shows `\u00fc` as `ü`, as backends that escape non-ASCII (PHP's json_encode) would otherwise be
 * unreadable. Escapes for quotes, backslashes, control characters and lone surrogates stay, so the
 * shown text is still the same JSON value. The Raw tab keeps the bytes as received.
 */
function readable(token: string): string {
  if (!token.includes('\\u')) {
    return token;
  }
  return token.replace(UNICODE_ESCAPE, (escape, high?: string, low?: string, single?: string) => {
    if (high && low) {
      return String.fromCharCode(parseInt(high, 16), parseInt(low, 16));
    }
    const code = parseInt(single ?? '', 16);
    const hidden = code < 0x20 || code === 0x22 || code === 0x5c || code === 0x7f;
    const surrogate = code >= 0xd800 && code <= 0xdfff;
    return hidden || surrogate || Number.isNaN(code) ? escape : String.fromCharCode(code);
  });
}

function isValidJson(text: string): boolean {
  try {
    JSON.parse(text);
    return true;
  } catch {
    return false;
  }
}

/** Indents XML by its tags; text-only elements stay on one line. */
export function formatXml(text: string, limit = DISPLAY_LIMIT): Capped<string> {
  const parts = text
    .slice(0, limit)
    .split(/(<[^>]+>)/)
    .map((part) => part.trim())
    .filter((part) => part !== '');
  const lines: string[] = [];
  let depth = 0;
  for (let i = 0; i < parts.length; i++) {
    const part = parts[i];
    const isTag = part.startsWith('<');
    if (isTag && part.startsWith('</')) {
      depth = Math.max(0, depth - 1);
      lines.push('  '.repeat(depth) + part);
    } else if (isTag && isOpeningTag(part) && !parts[i + 1]?.startsWith('<') && parts[i + 2]?.startsWith('</')) {
      lines.push('  '.repeat(depth) + part + parts[i + 1] + parts[i + 2]);
      i += 2;
    } else {
      lines.push('  '.repeat(depth) + part);
      if (isTag && isOpeningTag(part)) {
        depth++;
      }
    }
  }
  return { value: lines.join('\n'), truncated: text.length > limit };
}

function isOpeningTag(tag: string): boolean {
  return !tag.startsWith('</') && !tag.startsWith('<?') && !tag.startsWith('<!') && !tag.endsWith('/>');
}

/** Classic 16-bytes-per-line dump: offset, hex pairs, printable ASCII. */
export function hexDump(bytes: Uint8Array, limit = HEX_LIMIT): Capped<string> {
  const lines: string[] = [];
  const end = Math.min(bytes.length, limit);
  for (let offset = 0; offset < end; offset += 16) {
    const row = bytes.subarray(offset, Math.min(offset + 16, end));
    const hex = Array.from(row, (byte) => byte.toString(16).padStart(2, '0')).join(' ');
    const ascii = Array.from(row, (byte) => (byte >= 0x20 && byte < 0x7f ? String.fromCharCode(byte) : '.')).join('');
    lines.push(`${offset.toString(16).padStart(8, '0')}  ${hex.padEnd(47)}  ${ascii}`);
  }
  return { value: lines.join('\n'), truncated: bytes.length > limit };
}

export function formatSize(bytes: number): string {
  if (bytes < 1024) {
    return `${bytes} B`;
  }
  if (bytes < 1024 * 1024) {
    return `${(bytes / 1024).toFixed(1)} KB`;
  }
  return `${(bytes / 1024 / 1024).toFixed(1)} MB`;
}

export function formatDuration(ms: number): string {
  return ms < 1000 ? `${Math.round(ms)} ms` : `${(ms / 1000).toFixed(1)} s`;
}

/** Base64 data URL; the app CSP allows `data:` images but not `blob:`. */
export function dataUrl(bytes: Uint8Array, type: string): string {
  let binary = '';
  for (let i = 0; i < bytes.length; i += 0x8000) {
    binary += String.fromCharCode(...bytes.subarray(i, i + 0x8000));
  }
  return `data:${type};base64,${btoa(binary)}`;
}
