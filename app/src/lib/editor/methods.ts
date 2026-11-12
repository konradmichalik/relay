// Gives the method on each request line its `data-method` colour (base.css), the same as in the
// sidebar and the response header. The grammar only knows the three effect tiers, so the colour
// is read from the method's text.
import { syntaxTree } from '@codemirror/language';
import type { Extension, Range } from '@codemirror/state';
import { Decoration, EditorView, ViewPlugin, type DecorationSet, type ViewUpdate } from '@codemirror/view';
import { methodColor } from '../response/status';

const METHOD_NODES = new Set(['ReadMethod', 'WriteMethod', 'DestructiveMethod']);

function decorate(view: EditorView): DecorationSet {
  const marks: Range<Decoration>[] = [];
  for (const { from, to } of view.visibleRanges) {
    syntaxTree(view.state).iterate({
      from,
      to,
      enter: (node) => {
        if (!METHOD_NODES.has(node.name)) return;
        const method = view.state.sliceDoc(node.from, node.to);
        marks.push(Decoration.mark({ attributes: { 'data-method': methodColor(method) } }).range(node.from, node.to));
      },
    });
  }
  return Decoration.set(marks, true);
}

export function methodColors(): Extension {
  return ViewPlugin.fromClass(
    class {
      decorations: DecorationSet;

      constructor(view: EditorView) {
        this.decorations = decorate(view);
      }

      update(update: ViewUpdate): void {
        if (update.docChanged || update.viewportChanged || syntaxTree(update.startState) !== syntaxTree(update.state)) {
          this.decorations = decorate(update.view);
        }
      }
    },
    { decorations: (plugin) => plugin.decorations },
  );
}
