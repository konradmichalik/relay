// cURL paste (M2-12): a pasted `curl …` command becomes a request block. The conversion is the
// core's `relay import` logic behind IPC; anything it cannot read is pasted unchanged.
import { Facet, type Extension } from '@codemirror/state';
import { EditorView } from '@codemirror/view';

type Converter = (text: string) => Promise<string | null>;

/** Converts pasted cURL; read at paste time, so the latest handler always wins. */
export const pasteConverter = Facet.define<Converter, Converter | null>({
  combine: (converters) => converters[0] ?? null,
});

export function isCurlCommand(text: string): boolean {
  return /^curl(?:[ \t]|\\\r?\n)/.test(text.trim());
}

export interface Insertion {
  from: number;
  to: number;
  insert: string;
  /** Where the cursor goes: the end of the inserted request. */
  cursor: number;
}

function startsWithSeparator(text: string): boolean {
  return text.trimStart().startsWith('###');
}

function lastLine(text: string): string {
  const trimmed = text.trimEnd();
  return trimmed.slice(trimmed.lastIndexOf('\n') + 1);
}

/**
 * Places `converted` at `from..to` on lines of its own, one blank line from its neighbours, with a
 * `###` line wherever it would otherwise run into another request. Whitespace around the cursor is
 * replaced; the indentation of the following line is kept.
 */
export function pasteInsertion(doc: string, from: number, to: number, converted: string): Insertion {
  let start = from;
  while (start > 0 && /\s/.test(doc[start - 1])) start--;
  let end = to;
  let lineBreak = -1;
  while (end < doc.length && /\s/.test(doc[end])) {
    if (doc[end] === '\n') lineBreak = end;
    end++;
  }
  const contentAfter = end < doc.length;
  // Without text after, the whole whitespace run goes, so the file ends in one newline.
  if (contentAfter) end = lineBreak >= 0 ? lineBreak + 1 : to;

  const before = doc.slice(0, start);
  const block = `${converted.trimEnd()}\n`;
  let prefix = '';
  if (before.trim() !== '') {
    prefix = '\n\n';
    if (!startsWithSeparator(block) && !lastLine(before).startsWith('###')) prefix += '###\n';
  }
  let suffix = '';
  if (contentAfter) {
    suffix = '\n';
    if (!startsWithSeparator(doc.slice(end))) suffix += '###\n';
  }
  return {
    from: start,
    to: end,
    insert: prefix + block + suffix,
    cursor: start + prefix.length + block.length - 1,
  };
}

async function convertAndInsert(view: EditorView, convert: Converter, text: string): Promise<void> {
  let converted: string | null = null;
  try {
    converted = await convert(text);
  } catch {
    converted = null;
  }
  // Another file was opened meanwhile (a new state brings a new converter): the paste is void.
  if (view.state.facet(pasteConverter) !== convert) return;
  if (converted === null) {
    view.dispatch(view.state.replaceSelection(text), { userEvent: 'input.paste', scrollIntoView: true });
    return;
  }
  const { from, to } = view.state.selection.main;
  const change = pasteInsertion(view.state.doc.toString(), from, to, converted);
  view.dispatch({
    changes: { from: change.from, to: change.to, insert: change.insert },
    selection: { anchor: change.cursor },
    userEvent: 'input.paste',
    scrollIntoView: true,
  });
}

export function curlPaste(): Extension {
  return EditorView.domEventHandlers({
    paste(event, view) {
      const convert = view.state.facet(pasteConverter);
      const text = event.clipboardData?.getData('text/plain') ?? '';
      if (!convert || view.state.readOnly || !isCurlCommand(text)) return false;
      event.preventDefault();
      void convertAndInsert(view, convert, text);
      return true;
    },
  });
}
