// Schema deviations in a JSON response body (concept §7.4): the field each deviation's JSON pointer
// names gets a wavy underline and the message as title, so the mark is not carried by colour
// alone, and the schema line can reveal it.
import { ensureSyntaxTree, syntaxTree } from '@codemirror/language';
import { Facet, StateField, type EditorState, type Extension, type Range } from '@codemirror/state';
import { Decoration, EditorView, type DecorationSet } from '@codemirror/view';
import type { SyntaxNode } from '@lezer/common';

export interface BodyDeviation {
  /** JSON pointer of the deviating place, `""` for the body. */
  pointer: string;
  message: string;
}

export const bodyDeviations = Facet.define<BodyDeviation[], BodyDeviation[]>({
  combine: (values) => values.flat(),
});

const PUNCTUATION = new Set(['[', ']', ',', '{', '}', ':', '⚠']);
// Deviations are few, but the body may be large: parse at most this long to place them.
const PARSE_BUDGET_MS = 200;

function segments(pointer: string): string[] {
  return pointer === '' ? [] : pointer.slice(1).split('/').map((part) => part.replace(/~1/g, '/').replace(/~0/g, '~'));
}

function keyOf(state: EditorState, name: SyntaxNode): string | null {
  try {
    const value: unknown = JSON.parse(state.sliceDoc(name.from, name.to));
    return typeof value === 'string' ? value : null;
  } catch {
    return null;
  }
}

function values(node: SyntaxNode): SyntaxNode[] {
  const found: SyntaxNode[] = [];
  for (let child = node.firstChild; child; child = child.nextSibling) {
    if (!PUNCTUATION.has(child.name)) found.push(child);
  }
  return found;
}

/** One step down: the value and, for a property, its key. */
function step(state: EditorState, node: SyntaxNode, segment: string): { value: SyntaxNode; key: SyntaxNode | null } | null {
  if (node.name === 'Object') {
    for (const property of node.getChildren('Property')) {
      const key = property.getChild('PropertyName');
      const value = property.lastChild;
      if (key && value && value !== key && keyOf(state, key) === segment) return { value, key };
    }
    return null;
  }
  if (node.name === 'Array' && /^\d+$/.test(segment)) {
    const value = values(node)[Number(segment)];
    return value ? { value, key: null } : null;
  }
  return null;
}

/**
 * The text a deviation at `pointer` marks: the key of a property, else the value's first line.
 * A missing last segment (a required field) marks the object or array it is missing from.
 */
export function pointerRange(state: EditorState, pointer: string): { from: number; to: number } | null {
  const tree = ensureSyntaxTree(state, state.doc.length, PARSE_BUDGET_MS) ?? syntaxTree(state);
  const root = tree.topNode.firstChild;
  if (!root) return null;
  let current: { value: SyntaxNode; key: SyntaxNode | null } = { value: root, key: null };
  const parts = segments(pointer);
  for (const [index, segment] of parts.entries()) {
    const next = step(state, current.value, segment);
    if (!next && index === parts.length - 1) break;
    if (!next) return null;
    current = next;
  }
  const target = current.key ?? current.value;
  return { from: target.from, to: Math.min(target.to, state.doc.lineAt(target.from).to) };
}

function marks(state: EditorState): DecorationSet {
  // Several missing fields mark the same object; one mark carries all their messages.
  const messages = new Map<string, { from: number; to: number; lines: string[] }>();
  for (const deviation of state.facet(bodyDeviations)) {
    const range = pointerRange(state, deviation.pointer);
    if (!range || range.from >= range.to) continue;
    const key = `${range.from}:${range.to}`;
    const entry = messages.get(key) ?? { ...range, lines: [] };
    messages.set(key, { ...entry, lines: [...entry.lines, deviation.message] });
  }
  const ranges: Range<Decoration>[] = [...messages.values()].map(({ from, to, lines }) =>
    Decoration.mark({ class: 'rl-deviation', attributes: { title: lines.join('\n') } }).range(from, to),
  );
  return Decoration.set(ranges, true);
}

const deviationMarks = StateField.define<DecorationSet>({
  create: marks,
  update(value, tr) {
    const changed = tr.docChanged || tr.startState.facet(bodyDeviations) !== tr.state.facet(bodyDeviations);
    return changed ? marks(tr.state) : value;
  },
  provide: (field) => EditorView.decorations.from(field),
});

export function deviationHighlight(deviations: BodyDeviation[]): Extension {
  return [bodyDeviations.of(deviations), deviationMarks];
}

/** Selects the field of `pointer`, scrolls it into view and announces the deviation. */
export function revealPointer(view: EditorView, pointer: string): boolean {
  const range = pointerRange(view.state, pointer);
  if (!range) return false;
  const message = view.state.facet(bodyDeviations).find((deviation) => deviation.pointer === pointer)?.message;
  view.dispatch({
    selection: { anchor: range.from, head: range.to },
    effects: [EditorView.scrollIntoView(range.from, { y: 'center' }), ...(message ? [EditorView.announce.of(message)] : [])],
  });
  view.focus();
  return true;
}
