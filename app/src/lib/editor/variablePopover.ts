// Hover and ⌘I on `{{name}}` (concept §6.3): asks the core what the name resolves to and shows
// value, source and overridden sources in a popover. Only the latest request may show a result.
import { Facet, Prec, StateEffect, StateField, type Extension } from '@codemirror/state';
import {
  closeHoverTooltips,
  EditorView,
  hasHoverTooltips,
  hoverTooltip,
  keymap,
  showTooltip,
  type Command,
  type Tooltip,
} from '@codemirror/view';
import { mount, unmount } from 'svelte';
import type { VariableInfo } from '../ipc/contract';
import { charToByte } from './blocks';
import VariablePopover from './VariablePopover.svelte';
import { variableAt, type VariableRange } from './variables';

type Explain = (offset: number, text: string) => Promise<VariableInfo | null>;

/** Who explains a variable; read at request time, so the latest handler always wins. */
export const variableExplainer = Facet.define<Explain, Explain | null>({
  combine: (explainers) => explainers[0] ?? null,
});

const setPopover = StateEffect.define<Tooltip | null>();

/** The ⌘I popover; hover tooltips live in CodeMirror's own hover field. */
const popoverField = StateField.define<Tooltip | null>({
  create: () => null,
  update(value, tr) {
    for (const effect of tr.effects) {
      if (effect.is(setPopover)) return effect.value;
    }
    return value && (tr.docChanged || tr.selection) ? null : value;
  },
  provide: (field) => showTooltip.from(field),
});

function popover(range: VariableRange, info: VariableInfo): Tooltip {
  return {
    pos: range.from,
    end: range.to,
    above: false,
    create: () => {
      const dom = document.createElement('div');
      dom.className = 'rl-variable-popover';
      const component = mount(VariablePopover, { target: dom, props: { info } });
      return { dom, destroy: () => void unmount(component) };
    },
  };
}

export function variablePopover(): Extension {
  let latest = 0;

  async function explain(view: EditorView, range: VariableRange): Promise<Tooltip | null> {
    const explainer = view.state.facet(variableExplainer);
    if (!explainer) return null;
    const ticket = ++latest;
    const doc = view.state.doc;
    const text = doc.toString();
    let info: VariableInfo | null = null;
    try {
      // Two bytes past the start is inside the braces, whatever spacing the name has.
      info = await explainer(charToByte(text, range.from + 2), text);
    } catch {
      info = null;
    }
    if (ticket !== latest || view.state.doc !== doc || !info) return null;
    return popover(range, info);
  }

  const explainAtCursor: Command = (view) => {
    if (!view.state.facet(variableExplainer)) return false;
    const range = variableAt(view.state, view.state.selection.main.head);
    if (!range) {
      // ⌘I is reserved for variables; a stale request must not open a popover after it.
      latest++;
      return true;
    }
    void explain(view, range).then((tooltip) => {
      if (!tooltip) return;
      // The pointer may rest on the same name; one popover is enough.
      view.dispatch({ effects: [setPopover.of(tooltip), closeHoverTooltips] });
      // Focus stays in the text, so a screen reader would not notice the popover on its own.
      const summary = view.dom.querySelector('.rl-variable-popover')?.textContent?.replace(/\s+/g, ' ').trim();
      if (summary) view.dispatch({ effects: EditorView.announce.of(summary) });
    });
    return true;
  };

  const close: Command = (view) => {
    if (view.state.field(popoverField, false)) {
      view.dispatch({ effects: setPopover.of(null) });
      return true;
    }
    if (hasHoverTooltips(view.state)) {
      view.dispatch({ effects: closeHoverTooltips });
      return true;
    }
    return false;
  };

  return [
    popoverField,
    hoverTooltip(
      (view, pos, side) => {
        const range = variableAt(view.state, pos, side);
        const open = view.state.field(popoverField, false);
        if (!range || open?.pos === range.from) return null;
        return explain(view, range);
      },
      { hideOnChange: true },
    ),
    Prec.high(
      keymap.of([
        { key: 'Mod-i', run: explainAtCursor },
        { key: 'Escape', run: close },
      ]),
    ),
  ];
}
