// Pure logic behind the editor: the core reports UTF-8 byte spans, CodeMirror counts UTF-16 code
// units, so everything from the outline passes through `byteMapper` before it touches the view.
import type { Text } from '@codemirror/state';
import type { Diagnostic as LintDiagnostic } from '@codemirror/lint';
import type { FileOutline } from '../ipc/contract';

/** A request block in editor (UTF-16) offsets. */
export interface CharSpan {
  index: number;
  from: number;
  /** End of the block's last line, newline excluded. */
  to: number;
  /** Start of the request line. */
  requestFrom: number;
  /** Set for an `incomplete` block: where its first error starts and on which 1-based line. */
  blocked?: { pos: number; line: number } | null;
}

/** Where one end of a block header floats: the end of a line and how long that line is. */
export interface HeadAnchor {
  pos: number;
  chars: number;
}

/**
 * The header of a block is one line each: the result and Send chips next to the first line of the
 * block, the spec route next to the request line, so nothing needs a line of its own. When the
 * request line is also the line of the chips, both float on it and the route gives way.
 */
export interface HeadAnchors {
  chips: HeadAnchor;
  route: HeadAnchor;
}

/** The longest first line (title or comment) the chips still fit beside, about 450 px in a pane. */
export const CHIPS_FIT_CHARS = 43;
/** Up to this the chips show in full, beyond they shorten to icon and status (`data-tier`). */
export const FULL_CHIPS_CHARS = 24;

function utf8Length(code: number): number {
  if (code < 0x80) return 1;
  if (code < 0x800) return 2;
  // A surrogate pair is 4 bytes in UTF-8, counted as 2 per code unit.
  if (code >= 0xd800 && code <= 0xdfff) return 2;
  return 3;
}

/** Converts UTF-8 byte offsets of `text` to UTF-16 offsets; offsets past the end clamp to its length. */
export function byteMapper(text: string): (byte: number) => number {
  // Most files are pure ASCII, where both offsets agree and no table is needed.
  if (!/[^\x00-\x7f]/.test(text)) {
    return (byte) => Math.max(0, Math.min(byte, text.length));
  }
  const bytes = new Uint32Array(text.length + 1);
  for (let i = 0; i < text.length; i++) {
    bytes[i + 1] = bytes[i] + utf8Length(text.charCodeAt(i));
  }
  return (byte) => {
    let low = 0;
    let high = text.length;
    while (low < high) {
      const mid = (low + high + 1) >> 1;
      if (bytes[mid] <= byte) low = mid;
      else high = mid - 1;
    }
    return low;
  };
}

/** Request blocks of `outline` in offsets of `doc`, ordered as the core reports them. */
export function requestSpans(outline: FileOutline | null, doc: Text): CharSpan[] {
  if (!outline) return [];
  const toChar = byteMapper(doc.toString());
  return outline.requests.map((request) => {
    const from = toChar(request.span.start);
    // The core's span ends after the trailing newline, on the next block's `###` line. At the end of
    // the file there is no next line, so the empty last line stays inside: the cursor rests there
    // after typing the request, and ⌘↵ must still send.
    const end = Math.max(from, toChar(request.span.end));
    const to = end > from && end < doc.length && doc.sliceString(end - 1, end) === '\n' ? end - 1 : end;
    const lineNumber = Math.min(Math.max(request.line, 1), doc.lines);
    const requestFrom = Math.min(Math.max(doc.line(lineNumber).from, from), to);
    if (request.status === 'complete') return { index: request.index, from, to, requestFrom };
    const error = outline.diagnostics.find(
      (d) => d.severity === 'error' && d.span.start >= request.span.start && d.span.start <= request.span.end,
    );
    const blocked = error ? { pos: toChar(error.span.start), line: error.line } : { pos: requestFrom, line: lineNumber };
    return { index: request.index, from, to, requestFrom, blocked };
  });
}

/** The request under `pos`, or `null` outside every block. Both span ends count as inside. */
export function requestAt(spans: readonly CharSpan[], pos: number): CharSpan | null {
  return spans.find((span) => span.from <= pos && pos <= span.to) ?? null;
}

/** The lines a block shows its background on: the span without leading and trailing blank lines. */
export function visibleLines(doc: Text, span: CharSpan): { first: number; last: number } | null {
  let first = doc.lineAt(span.from).number;
  let last = doc.lineAt(span.to).number;
  while (first <= last && doc.line(first).text.trim() === '') first++;
  while (last >= first && doc.line(last).text.trim() === '') last--;
  return first <= last ? { first, last } : null;
}

export function headAnchors(doc: Text, span: CharSpan): HeadAnchors {
  const request = doc.lineAt(span.requestFrom);
  const lines = visibleLines(doc, span);
  const first = lines ? doc.line(lines.first) : request;
  // A longer title or comment would push the chips below its line: the request line takes them.
  const chipsLine = first.length <= CHIPS_FIT_CHARS ? first : request;
  const anchor = (line: { to: number; length: number }): HeadAnchor => ({ pos: line.to, chars: line.length });
  return { chips: anchor(chipsLine), route: anchor(request) };
}

export function lintDiagnostics(outline: FileOutline | null, doc: Text): LintDiagnostic[] {
  if (!outline) return [];
  const toChar = byteMapper(doc.toString());
  return outline.diagnostics.map((diagnostic) => {
    const from = toChar(diagnostic.span.start);
    return {
      from,
      to: Math.max(from, toChar(diagnostic.span.end)),
      severity: diagnostic.severity,
      message: diagnostic.message,
      source: diagnostic.kind,
    };
  });
}

/**
 * The smallest single replacement that turns `before` into `after`. Replacing only the changed
 * middle lets CodeMirror map the cursor, so a reload from disk keeps it where it was.
 */
export function minimalChange(before: string, after: string): { from: number; to: number; insert: string } | null {
  if (before === after) return null;
  const max = Math.min(before.length, after.length);
  let prefix = 0;
  while (prefix < max && before.charCodeAt(prefix) === after.charCodeAt(prefix)) prefix++;
  let suffix = 0;
  while (
    suffix < max - prefix &&
    before.charCodeAt(before.length - 1 - suffix) === after.charCodeAt(after.length - 1 - suffix)
  ) {
    suffix++;
  }
  return { from: prefix, to: before.length - suffix, insert: after.slice(prefix, after.length - suffix) };
}

/** UTF-8 byte offset of the UTF-16 offset `pos` in `text`, as the core expects it. */
export function charToByte(text: string, pos: number): number {
  const end = Math.max(0, Math.min(pos, text.length));
  let bytes = 0;
  for (let i = 0; i < end; i++) bytes += utf8Length(text.charCodeAt(i));
  return bytes;
}

/** 1-based line and column of `pos`; the column counts characters, so an emoji is one column. */
export function cursorPosition(doc: Text, pos: number): { line: number; column: number } {
  const line = doc.lineAt(pos);
  return { line: line.number, column: [...line.text.slice(0, pos - line.from)].length + 1 };
}

/** Start of the request line of request `index`, `null` when the outline does not know it. */
export function revealPosition(spans: readonly CharSpan[], index: number): number | null {
  return spans.find((span) => span.index === index)?.requestFrom ?? null;
}

/** Start of 1-based `line`, clamped to the last line; `null` until the file's text is loaded. */
export function linePosition(doc: Text, line: number, loaded: boolean): number | null {
  return loaded ? doc.line(Math.max(1, Math.min(line, doc.lines))).from : null;
}
