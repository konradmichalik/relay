// Field descriptions in a JSON response body (concept §7.4): hovering a key, or ⌘I with the cursor
// in a property, shows type, required, description and the schema it comes from, taken from the
// response the spec documents for this status. Keys the schema does not list get a dotted
// underline and a title, so the mark is not carried by colour alone.
import { syntaxTree } from '@codemirror/language';
import { Facet, Prec, StateEffect, StateField, type EditorState, type Extension, type Range } from '@codemirror/state';
import {
  closeHoverTooltips,
  Decoration,
  EditorView,
  hasHoverTooltips,
  hoverTooltip,
  keymap,
  showTooltip,
  ViewPlugin,
  type Command,
  type DecorationSet,
  type Tooltip,
  type ViewUpdate,
} from '@codemirror/view';
import type { SyntaxNode } from '@lezer/common';
import { t } from '../i18n';
import type { JsonSchema } from '../ipc/spec-contract';
import { fieldAt, type FieldLookup } from '../spec/schema';

/** The documented schema of the body shown: bundled schema, its component name and the status entry. */
export interface BodySchema {
  schema: JsonSchema;
  name: string | null;
  /** The `responses` key it was taken from (`200`, `2XX`, `default`). */
  status: string;
}

export const bodySchema = Facet.define<BodySchema | null, BodySchema | null>({
  combine: (values) => values.find((value) => value !== null) ?? null,
});

export interface KeyAt {
  path: (string | number)[];
  from: number;
  to: number;
}

const PUNCTUATION = new Set(['[', ']', ',', '{', '}', ':']);

function keyText(state: EditorState, node: SyntaxNode): string | null {
  try {
    const value: unknown = JSON.parse(state.sliceDoc(node.from, node.to));
    return typeof value === 'string' ? value : null;
  } catch {
    return null;
  }
}

/** The key path of a `Property` node, from the body root. */
function propertyPath(state: EditorState, property: SyntaxNode): (string | number)[] | null {
  const path: (string | number)[] = [];
  let from: SyntaxNode = property;
  let node: SyntaxNode | null = property;
  while (node) {
    if (node.name === 'Property') {
      const name = node.getChild('PropertyName');
      const key = name ? keyText(state, name) : null;
      if (key === null) return null;
      path.unshift(key);
    } else if (node.name === 'Array') {
      // `from` is the element we came up through; its index counts the values before it.
      let index = 0;
      for (let child = node.firstChild; child && child.from < from.from; child = child.nextSibling) {
        if (!PUNCTUATION.has(child.name)) index++;
      }
      path.unshift(index);
    }
    from = node;
    node = node.parent;
  }
  return path;
}

/** The key under `pos` (hover), or of the property the cursor is in (⌘I). */
export function keyAt(state: EditorState, pos: number, enclosing: boolean): KeyAt | null {
  let node: SyntaxNode | null = syntaxTree(state).resolveInner(pos, 1);
  if (node.name !== 'PropertyName' && !enclosing) {
    node = syntaxTree(state).resolveInner(pos, -1);
  }
  while (node && node.name !== 'Property' && (enclosing || node.name === 'PropertyName')) {
    node = node.parent;
  }
  if (!node || node.name !== 'Property') return null;
  const name = node.getChild('PropertyName');
  if (!name || (!enclosing && (pos < name.from || pos > name.to))) return null;
  const path = propertyPath(state, node);
  return path ? { path, from: name.from, to: name.to } : null;
}

function lookup(state: EditorState, key: KeyAt): FieldLookup {
  const documented = state.facet(bodySchema);
  return documented ? fieldAt(documented.schema, documented.schema, key.path) : null;
}

function formatValue(value: unknown): string {
  return typeof value === 'string' ? value : JSON.stringify(value);
}

/** The tooltip as text lines, also announced for ⌘I. */
export function describeField(found: Exclude<FieldLookup, null>, documented: BodySchema): { title: string; lines: string[] } {
  const where = (source: string | null) =>
    source ? t('spec.hover.source', { schema: source, status: documented.status }) : t('spec.hover.sourceInline', { status: documented.status });
  if (found.kind === 'unknown') {
    return { title: found.name, lines: [t('spec.hover.undocumented'), where(found.source)] };
  }
  const info = found.info;
  const lines = [`${info.type} · ${t(info.required ? 'spec.hover.required' : 'spec.hover.optional')}${info.deprecated ? ` · ${t('spec.deprecated')}` : ''}`];
  if (info.description) lines.push(info.description);
  if (info.enumValues.length > 0) lines.push(t('spec.hover.values', { values: info.enumValues.map(formatValue).join(', ') }));
  lines.push(where(info.source));
  return { title: info.name, lines };
}

function tooltipDom(found: Exclude<FieldLookup, null>, documented: BodySchema): HTMLElement {
  const { title, lines } = describeField(found, documented);
  const dom = document.createElement('div');
  dom.className = 'rl-field';
  dom.setAttribute('role', 'tooltip');
  const name = document.createElement('div');
  name.className = 'rl-field-name';
  name.textContent = title;
  dom.append(name);
  lines.forEach((line, index) => {
    const row = document.createElement('div');
    row.className = index === 0 ? 'rl-field-type' : index === lines.length - 1 ? 'rl-field-source' : 'rl-field-text';
    row.textContent = line;
    dom.append(row);
  });
  return dom;
}

function tooltipFor(state: EditorState, key: KeyAt): Tooltip | null {
  const documented = state.facet(bodySchema);
  const found = lookup(state, key);
  if (!documented || !found) return null;
  return { pos: key.from, end: key.to, above: true, create: () => ({ dom: tooltipDom(found, documented) }) };
}

const setPinned = StateEffect.define<Tooltip | null>();

const pinnedField = StateField.define<Tooltip | null>({
  create: () => null,
  update(value, tr) {
    for (const effect of tr.effects) {
      if (effect.is(setPinned)) return effect.value;
    }
    return value && (tr.docChanged || tr.selection) ? null : value;
  },
  provide: (field) => showTooltip.from(field),
});

/** ⌘I: the keyboard path to the hover, announced because focus stays in the body. */
const explainAtCursor: Command = (view) => {
  const documented = view.state.facet(bodySchema);
  if (!documented) return false;
  const key = keyAt(view.state, view.state.selection.main.head, true);
  const found = key && lookup(view.state, key);
  if (!key || !found) {
    view.dispatch({ effects: EditorView.announce.of(t('spec.hover.none')) });
    return true;
  }
  const { title, lines } = describeField(found, documented);
  view.dispatch({ effects: [setPinned.of(tooltipFor(view.state, key)), closeHoverTooltips, EditorView.announce.of([title, ...lines].join('. '))] });
  return true;
};

/** ⎋ closes the pinned field and the hover, so neither needs the pointer to go away. */
const closeTooltips: Command = (view) => {
  if (!view.state.field(pinnedField, false) && !hasHoverTooltips(view.state)) return false;
  view.dispatch({ effects: [setPinned.of(null), closeHoverTooltips] });
  return true;
};

/** A hover shows wherever focus is, so ⎋ reaches it from outside the body as well. */
const escapeOutside = ViewPlugin.define((view) => {
  const onKey = (event: KeyboardEvent) => {
    if (event.key === 'Escape' && !event.defaultPrevented && closeTooltips(view)) event.preventDefault();
  };
  document.addEventListener('keydown', onKey);
  return { destroy: () => document.removeEventListener('keydown', onKey) };
});

const undocumentedMark = (title: string) => Decoration.mark({ class: 'rl-undocumented', attributes: { title } });

/** Marks the undocumented keys in the visible part of the body only; bodies can be large. */
function undocumentedKeys(view: EditorView): DecorationSet {
  const documented = view.state.facet(bodySchema);
  if (!documented) return Decoration.none;
  const marks: Range<Decoration>[] = [];
  const title = t('spec.hover.undocumented');
  for (const { from, to } of view.visibleRanges) {
    syntaxTree(view.state).iterate({
      from,
      to,
      enter: (node) => {
        if (node.name !== 'Property') return;
        const key = keyAt(view.state, node.from, true);
        if (key && lookup(view.state, key)?.kind === 'unknown') marks.push(undocumentedMark(title).range(key.from, key.to));
      },
    });
  }
  return Decoration.set(marks, true);
}

const undocumentedPlugin = ViewPlugin.fromClass(
  class {
    decorations: DecorationSet;
    constructor(view: EditorView) {
      this.decorations = undocumentedKeys(view);
    }
    update(update: ViewUpdate) {
      const schemaChanged = update.startState.facet(bodySchema) !== update.state.facet(bodySchema);
      if (update.docChanged || update.viewportChanged || schemaChanged || syntaxTree(update.startState) !== syntaxTree(update.state)) {
        this.decorations = undocumentedKeys(update.view);
      }
    }
  },
  { decorations: (plugin) => plugin.decorations },
);

export function bodyHover(): Extension {
  return [
    pinnedField,
    undocumentedPlugin,
    hoverTooltip((view, pos) => {
      const key = keyAt(view.state, pos, false);
      return key ? tooltipFor(view.state, key) : null;
    }),
    Prec.high(
      keymap.of([
        { key: 'Mod-i', run: explainAtCursor },
        { key: 'Escape', run: closeTooltips },
      ]),
    ),
    escapeOutside,
  ];
}
