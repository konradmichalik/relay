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

/** Moves the cursor to the error that blocks `span` and tells screen readers why nothing was sent. */
function showBlocker(view: EditorView, span: CharSpan): void {
  if (!span.blocked) return;
  const message = t('editor.send.blocked', { line: String(span.blocked.line) });
  view.dispatch({
    selection: { anchor: span.blocked.pos },
    effects: [EditorView.scrollIntoView(span.blocked.pos, { y: 'nearest' }), EditorView.announce.of(message)],
  });
  view.focus();
}

class SendChip extends WidgetType {
  constructor(
    readonly span: CharSpan,
    readonly active: boolean,
    readonly placement: ChipAnchor['placement'],
  ) {
    super();
  }

  get index(): number {
    return this.span.index;
  }

  get blockedLine(): number | null {
    return this.span.blocked?.line ?? null;
  }

  eq(other: SendChip): boolean {
    return (
      other.index === this.index &&
      other.active === this.active &&
      other.placement === this.placement &&
      other.blockedLine === this.blockedLine
    );
  }

  toDOM(view: EditorView): HTMLElement {
    const button = document.createElement('button');
    button.type = 'button';
    button.className = this.active ? 'rl-send rl-send-active' : 'rl-send';
    // ⌘↵ is the keyboard path; a tab stop inside the text would only get in the way.
    button.tabIndex = -1;
    button.dataset.requestIndex = String(this.index);
    const blocked = this.blockedLine;
    if (blocked === null) {
      button.setAttribute('aria-label', t('editor.send.label'));
    } else {
      // aria-disabled instead of disabled: the chip keeps its tooltip and a click still points at the error.
      const reason = t('editor.send.blocked', { line: String(blocked) });
      button.classList.add('rl-send-blocked');
      button.setAttribute('aria-disabled', 'true');
      button.setAttribute('aria-label', reason);
      button.title = reason;
    }
    const label = document.createElement('span');
    label.textContent = t('editor.send');
    const shortcut = document.createElement('kbd');
    shortcut.textContent = '⌘↵';
    button.append(playIcon(), label, shortcut);
    // Keep focus and cursor in the text, so the click does not move the active block.
    button.addEventListener('mousedown', (event) => event.preventDefault());
    button.addEventListener('click', () => sendSpan(view, currentSpan(view.state, this.index)));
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
    const widget = new SendChip(span, span === active, anchor.placement);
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
        blocked: span.blocked && { ...span.blocked, pos: tr.changes.mapPos(span.blocked.pos, -1) },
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

/** The span of request `index` now; a chip kept across edits may hold an outdated one. */
function currentSpan(state: EditorState, index: number): CharSpan | null {
  return state.field(blocksField, false)?.spans.find((span) => span.index === index) ?? null;
}

function sendSpan(view: EditorView, span: CharSpan | null): void {
  const send = view.state.facet(sendHandler);
  if (span?.blocked) showBlocker(view, span);
  else if (span && send) send(span.index);
}

/** `RequestOutline.index` of the request under the cursor, `null` outside every block. */
export function activeRequest(state: EditorState): number | null {
  return state.field(blocksField, false)?.active?.index ?? null;
}

/**
 * ⌘↵: sends the request under the cursor; outside every block it still eats the key. A block with
 * a syntax error is not sent: the cursor moves to the error instead.
 */
export const sendUnderCursor: Command = (view) => {
  sendSpan(view, view.state.field(blocksField, false)?.active ?? null);
  // Returning true keeps the default keymap from inserting a blank line.
  return true;
};

export function requestBlocks(): Extension {
  return [blocksField, Prec.high(keymap.of([{ key: 'Mod-Enter', run: sendUnderCursor }]))];
}
