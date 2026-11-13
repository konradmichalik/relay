// The hits of the field in the response's tab bar: every occurrence of the query is marked in the
// body, the current one stronger. CodeMirror's own search panel (⌘F) stays as it is.
import { RangeSetBuilder, StateEffect, StateField, type EditorState } from '@codemirror/state';
import { Decoration, EditorView, type DecorationSet } from '@codemirror/view';

/** Start offsets of the non-overlapping occurrences of `query` in `text`, ignoring case. */
export function findMatches(text: string, query: string): number[] {
  if (!query) return [];
  const haystack = text.toLowerCase();
  const needle = query.toLowerCase();
  const found: number[] = [];
  for (let from = 0; ; ) {
    const at = haystack.indexOf(needle, from);
    if (at < 0) break;
    found.push(at);
    from = at + needle.length;
  }
  return found;
}

export const setHits = StateEffect.define<{ query: string; current: number }>();

export interface Hits {
  query: string;
  current: number;
  matches: number[];
  decorations: DecorationSet;
}

function build(state: EditorState, query: string, current: number): Hits {
  const matches = findMatches(state.doc.toString(), query);
  const builder = new RangeSetBuilder<Decoration>();
  matches.forEach((at, index) => {
    builder.add(at, at + query.length, Decoration.mark({ class: index === current ? 'rl-hit rl-hit-current' : 'rl-hit' }));
  });
  return { query, current, matches, decorations: builder.finish() };
}

export const hitsField = StateField.define<Hits>({
  create: () => ({ query: '', current: 0, matches: [], decorations: Decoration.none }),
  update(value, tr) {
    for (const effect of tr.effects) {
      if (effect.is(setHits)) return build(tr.state, effect.value.query, effect.value.current);
    }
    return tr.docChanged && value.query ? build(tr.state, value.query, value.current) : value;
  },
  provide: (field) => EditorView.decorations.from(field, (value) => value.decorations),
});

/** The body view of the shown response, if a text body is shown. */
export function bodyView(root: ParentNode = document): EditorView | null {
  const dom = root.querySelector<HTMLElement>('.code-view .cm-editor');
  return dom ? EditorView.findFromDOM(dom) : null;
}

/** Marks `query` in the body, makes hit `current` the current one and scrolls it into view. */
export function showHits(query: string, current: number, root: ParentNode = document): { total: number; current: number } {
  const view = bodyView(root);
  if (!view) return { total: 0, current: 0 };
  view.dispatch({ effects: setHits.of({ query, current }) });
  const hits = view.state.field(hitsField);
  const at = hits.matches[hits.current];
  if (at !== undefined) view.dispatch({ effects: EditorView.scrollIntoView(at, { y: 'center' }) });
  return { total: hits.matches.length, current: hits.current };
}
