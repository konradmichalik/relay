// Edit › Find in Response (⌘⇧F): ⌘F belongs to whichever view has focus, so the menu item reaches
// the response body's own CodeMirror search from anywhere in the window.
import { openSearchPanel } from '@codemirror/search';
import { EditorView } from '@codemirror/view';

/** Opens the search of the shown response body; `false` when no text body is shown. */
export function openResponseSearch(root: ParentNode | undefined = globalThis.document): boolean {
  const dom = root?.querySelector<HTMLElement>('.pane.response .code-view .cm-editor');
  const view = dom ? EditorView.findFromDOM(dom) : null;
  if (!view) {
    return false;
  }
  view.focus();
  return openSearchPanel(view);
}
