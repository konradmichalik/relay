// Hover and ⌘I on the path of a handler or body file (`> checks.js`, `< ./body.json`): the file
// is not part of the `.http` text, so the editor offers to show it. Reading it is the view's
// business (`fileReferenceOpener`); the editor only knows where such a path sits.
import { ensureSyntaxTree, syntaxTree } from '@codemirror/language';
import { Facet, Prec, type EditorState, type Extension } from '@codemirror/state';
import { hoverTooltip, keymap, type Command, type Tooltip } from '@codemirror/view';
import { t } from '../i18n';

/** The lines whose path names a file relay reads: both handler kinds and a body from a file. */
const OWNERS = new Set(['ResponseHandler', 'PreRequestHandler', 'FileInclude']);

/** A file path in editor offsets, as written. */
export interface FileReference {
  from: number;
  to: number;
  path: string;
}

/**
 * The handler or body file path at `pos`. A path with `{{variables}}` depends on the
 * environment and is left to the variable popover. Without `side` both sides count (⌘I).
 */
export function fileReferenceAt(state: EditorState, pos: number, side?: -1 | 1): FileReference | null {
  const tree = ensureSyntaxTree(state, Math.min(state.doc.length, pos + 1), 50) ?? syntaxTree(state);
  for (const direction of side ? [side] : ([1, -1] as const)) {
    for (let node: ReturnType<typeof tree.resolveInner> | null = tree.resolveInner(pos, direction); node; node = node.parent) {
      if (node.name !== 'FilePath') continue;
      const path = state.sliceDoc(node.from, node.to).trim();
      const readable = OWNERS.has(node.parent?.name ?? '') && path !== '' && !path.includes('{{');
      return readable ? { from: node.from, to: node.to, path } : null;
    }
  }
  return null;
}

type Open = (path: string) => void;

/** Who shows a referenced file; without one the editor offers nothing. */
export const fileReferenceOpener = Facet.define<Open, Open | null>({
  combine: (openers) => openers[0] ?? null,
});

function offer(reference: FileReference, open: Open): Tooltip {
  return {
    pos: reference.from,
    end: reference.to,
    above: false,
    create: () => {
      const dom = document.createElement('div');
      dom.className = 'rl-file-peek';
      const button = document.createElement('button');
      button.type = 'button';
      button.textContent = t('editor.file.show');
      button.addEventListener('click', () => open(reference.path));
      const key = document.createElement('kbd');
      key.textContent = '⌘I';
      dom.append(button, key);
      return { dom };
    },
  };
}

export function filePeek(): Extension {
  // Before the variable popover, which keeps ⌘I to itself wherever no variable is.
  const showAtCursor: Command = (view) => {
    const open = view.state.facet(fileReferenceOpener);
    const reference = open && fileReferenceAt(view.state, view.state.selection.main.head);
    if (!open || !reference) return false;
    open(reference.path);
    return true;
  };

  return [
    hoverTooltip(
      (view, pos, side) => {
        const open = view.state.facet(fileReferenceOpener);
        const reference = open && fileReferenceAt(view.state, pos, side);
        return open && reference ? offer(reference, open) : null;
      },
      { hideOnChange: true },
    ),
    Prec.highest(keymap.of([{ key: 'Mod-i', run: showAtCursor }])),
  ];
}
