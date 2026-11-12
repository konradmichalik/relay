// Pure helpers behind the variable popover: where `{{name}}` sits and how a source reads.
import { ensureSyntaxTree, syntaxTree } from '@codemirror/language';
import type { EditorState } from '@codemirror/state';
import { t, type MessageKey } from '../i18n';
import type { VariableSource, VariableSourceKind } from '../ipc/contract';

/** A `{{name}}` reference in editor offsets, braces included. */
export interface VariableRange {
  from: number;
  to: number;
  name: string;
}

/**
 * The `{{name}}` at `pos`. Without `side` both sides count, so a cursor right before or after
 * the braces still finds it (⌘I); hover passes the side the pointer is on.
 */
export function variableAt(state: EditorState, pos: number, side?: -1 | 1): VariableRange | null {
  const tree = ensureSyntaxTree(state, Math.min(state.doc.length, pos + 1), 50) ?? syntaxTree(state);
  for (const direction of side ? [side] : ([1, -1] as const)) {
    // Variables are tokens of the outer grammar, also inside JSON bodies (overlay parse).
    const node = tree.resolveInner(pos, direction);
    if (node.name === 'Variable') {
      const name = state.sliceDoc(node.from, node.to).replace(/^\{\{|\}\}$/g, '').trim();
      return { from: node.from, to: node.to, name };
    }
  }
  return null;
}

const kindKeys: Record<VariableSourceKind, MessageKey> = {
  inline: 'editor.variable.kind.inline',
  global: 'editor.variable.kind.global',
  publicEnv: 'editor.variable.kind.publicEnv',
  privateEnv: 'editor.variable.kind.privateEnv',
  dynamic: 'editor.variable.kind.dynamic',
  processEnv: 'editor.variable.kind.processEnv',
  preRequest: 'editor.variable.kind.preRequest',
};

/** One line per source, as on the Variables board: `Env file · http-client.env.json › local, line 3`. */
export function describeSource(source: VariableSource): string {
  const kind = t(kindKeys[source.kind]);
  let where = [source.file, source.environment].filter((part) => part !== null && part !== '').join(' › ');
  if (source.line !== null) {
    const line = t('editor.variable.line', { line: String(source.line) });
    where = where ? `${where}, ${line}` : line;
  }
  return where ? `${kind} · ${where}` : kind;
}
