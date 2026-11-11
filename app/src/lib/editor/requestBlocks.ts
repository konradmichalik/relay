// Request blocks in the view: the core's spans (never the Lezer tree) decide where a request starts
// and ends, which one is under the cursor, where the Send chip sits and what ⌘↵ sends.
import { Facet, Prec, StateEffect, StateField, type EditorState, type Extension } from '@codemirror/state';
import { Decoration, EditorView, keymap, WidgetType, type Command, type DecorationSet } from '@codemirror/view';
import { t } from '../i18n';
import { chipAnchor, requestAt, visibleLines, type CharSpan, type ChipAnchor } from './blocks';

type SendHandler = (index: number) => void;

/** Who receives a send; read at click or key time, so the latest handler always wins. */
export const sendHandler = Facet.define<SendHandler, SendHandler | null>({
  combine: (handlers) => handlers[0] ?? null,
});

/** Replaces the blocks with the spans of a fresh outline. */
export const setRequestSpans = StateEffect.define<CharSpan[]>();

interface Blocks {
  spans: CharSpan[];
  active: CharSpan | null;
  decorations: DecorationSet;
}

const SVG = 'http://www.w3.org/2000/svg';

function playIcon(): SVGSVGElement {
  const svg = document.createElementNS(SVG, 'svg');
  svg.setAttribute('width', '8');
  svg.setAttribute('height', '8');
  svg.setAttribute('viewBox', '0 0 24 24');
  svg.setAttribute('fill', 'currentColor');
  svg.setAttribute('aria-hidden', 'true');
  const path = document.createElementNS(SVG, 'path');
  path.setAttribute('d', 'M6 4v16l14-8z');
  svg.append(path);
  return svg;
}

class SendChip extends WidgetType {
  constructor(
    readonly index: number,
    readonly active: boolean,
    readonly placement: ChipAnchor['placement'],
  ) {
    super();
  }

  eq(other: SendChip): boolean {
    return other.index === this.index && other.active === this.active && other.placement === this.placement;
  }

  toDOM(view: EditorView): HTMLElement {
    const button = document.createElement('button');
    button.type = 'button';
    button.className = this.active ? 'rl-send rl-send-active' : 'rl-send';
    // ⌘↵ is the keyboard path; a tab stop inside the text would only get in the way.
    button.tabIndex = -1;
    button.dataset.requestIndex = String(this.index);
    button.setAttribute('aria-label', t('editor.send.label'));
    const label = document.createElement('span');
    label.textContent = t('editor.send');
    const shortcut = document.createElement('kbd');
    shortcut.textContent = '⌘↵';
    button.append(playIcon(), label, shortcut);
    // Keep focus and cursor in the text, so the click does not move the active block.
    button.addEventListener('mousedown', (event) => event.preventDefault());
    button.addEventListener('click', () => view.state.facet(sendHandler)?.(this.index));
    if (this.placement === 'afterSeparator') return button;
    const line = document.createElement('div');
    line.className = 'rl-send-line';
    line.append(button);
    return line;
  }

  ignoreEvent(): boolean {
    return true;
  }
}

function lineClass(number: number, first: number, last: number): string {
  let name = 'rl-block';
  if (number === first) name += ' rl-block-first';
  if (number === last) name += ' rl-block-last';
  return name;
}

function buildDecorations(state: EditorState, spans: readonly CharSpan[], active: CharSpan | null): DecorationSet {
  const ranges = spans.map((span) => {
    const anchor = chipAnchor(state.doc, span);
    const widget = new SendChip(span.index, span === active, anchor.placement);
    return anchor.placement === 'afterSeparator'
      ? Decoration.widget({ widget, side: 1 }).range(anchor.pos)
      : Decoration.widget({ widget, side: -1, block: true }).range(anchor.pos);
  });
  const lines = active ? visibleLines(state.doc, active) : null;
  if (lines) {
    for (let number = lines.first; number <= lines.last; number++) {
      const attributes = { class: lineClass(number, lines.first, lines.last) };
      ranges.push(Decoration.line({ attributes }).range(state.doc.line(number).from));
    }
  }
  return Decoration.set(ranges, true);
}

const blocksField = StateField.define<Blocks>({
  create: () => ({ spans: [], active: null, decorations: Decoration.none }),
  update(value, tr) {
    let spans = value.spans;
    if (tr.docChanged) {
      // Edits arrive before the next outline; mapping keeps the blocks roughly in place until then.
      spans = spans.map((span) => ({
        index: span.index,
        from: tr.changes.mapPos(span.from, -1),
        to: tr.changes.mapPos(span.to, 1),
        requestFrom: tr.changes.mapPos(span.requestFrom, -1),
      }));
    }
    for (const effect of tr.effects) {
      if (effect.is(setRequestSpans)) spans = effect.value;
    }
    const active = requestAt(spans, tr.state.selection.main.head);
    if (spans === value.spans && active?.index === value.active?.index) return value;
    return { spans, active, decorations: buildDecorations(tr.state, spans, active) };
  },
  provide: (field) => EditorView.decorations.from(field, (value) => value.decorations),
});

/** `RequestOutline.index` of the request under the cursor, `null` outside every block. */
export function activeRequest(state: EditorState): number | null {
  return state.field(blocksField, false)?.active?.index ?? null;
}

/** ⌘↵: sends the request under the cursor; outside every block it still eats the key. */
export const sendUnderCursor: Command = (view) => {
  const index = activeRequest(view.state);
  const send = view.state.facet(sendHandler);
  if (index !== null && send) send(index);
  // Returning true keeps the default keymap from inserting a blank line.
  return true;
};

export function requestBlocks(): Extension {
  return [blocksField, Prec.high(keymap.of([{ key: 'Mod-Enter', run: sendUnderCursor }]))];
}
