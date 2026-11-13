// Request blocks in the view: the core's spans (never the Lezer tree) decide where a request starts
// and ends, which one is under the cursor, where the Send chip sits and what ⌘↵ sends.
import { Facet, Prec, StateEffect, StateField, type EditorState, type Extension } from '@codemirror/state';
import { Decoration, EditorView, keymap, WidgetType, type Command, type DecorationSet } from '@codemirror/view';
import { t } from '../i18n';
import { FULL_CHIPS_CHARS, headAnchors, requestAt, visibleLines, type CharSpan } from './blocks';
import { iconElement } from '../icons/dom';
import type { ResultChip } from '../state/resultChip';
import { attachTooltip } from '../ui/tooltip';

type SendHandler = (index: number) => void;

/** Who receives a send; read at click or key time, so the latest handler always wins. */
export const sendHandler = Facet.define<SendHandler, SendHandler | null>({
  combine: (handlers) => handlers[0] ?? null,
});

/** Replaces the blocks with the spans of a fresh outline. */
export const setRequestSpans = StateEffect.define<CharSpan[]>();

/** What the block header says about the spec (concept §7.3); built by `specLabels` in `specLabel.ts`. */
export type SpecLabel =
  | { kind: 'matched'; text: string; deprecated: boolean }
  | { kind: 'ambiguous'; options: { value: string; text: string }[] }
  | { kind: 'notInSpec' };

/** Replaces the spec labels, by `RequestOutline.index`. */
export const setSpecLabels = StateEffect.define<ReadonlyMap<number, SpecLabel>>();

/** Replaces the latest-result chips of the block headers, by `RequestOutline.index`. */
export const setResultChips = StateEffect.define<ReadonlyMap<number, ResultChip>>();

export interface SpecLabelHandler {
  /** A matched label was clicked: show the docs of request `index`. */
  show: (index: number) => void;
  /** The chooser of an ambiguous request picked `value` (an option value). */
  choose: (index: number, value: string) => void;
}

export const specLabelHandler = Facet.define<SpecLabelHandler, SpecLabelHandler | null>({
  combine: (handlers) => handlers[0] ?? null,
});

interface Blocks {
  spans: CharSpan[];
  active: CharSpan | null;
  labels: ReadonlyMap<number, SpecLabel>;
  chips: ReadonlyMap<number, ResultChip>;
  decorations: DecorationSet;
}

const NO_LABELS: ReadonlyMap<number, SpecLabel> = new Map();
const NO_CHIPS: ReadonlyMap<number, ResultChip> = new Map();

/** The latest result of a request, in front of its Send chip ("200 · 184 ms · 2/2"). */
function resultDom(chip: ResultChip): HTMLElement {
  const element = document.createElement('span');
  element.className = `rl-result rl-result-${chip.tone}`;
  // An image with the full sentence: a label on a plain span is not reliably announced.
  element.setAttribute('role', 'img');
  element.setAttribute('aria-label', chip.label);
  // The status stays when the chip shortens next to a long line; the rest is in the tooltip.
  const [status, ...rest] = chip.text.split(' · ');
  const more = document.createElement('span');
  more.className = 'rl-result-more';
  more.textContent = rest.length > 0 ? ` · ${rest.join(' · ')}` : '';
  element.append(status, more);
  attachTooltip(element, () => chip.label);
  return element;
}

function labelKey(label: SpecLabel | null): string {
  if (!label) return '';
  if (label.kind === 'matched') return `m:${label.text}:${label.deprecated}`;
  if (label.kind === 'ambiguous') return `a:${label.options.map((option) => option.value).join('|')}`;
  return 'n';
}

/** The spec part of a block header; mouse only, like the chip: the Docs tab is the keyboard path. */
function specLabelDom(view: EditorView, index: number, label: SpecLabel): HTMLElement {
  if (label.kind === 'notInSpec') {
    const note = document.createElement('span');
    note.className = 'rl-spec rl-spec-none';
    note.textContent = t('spec.notInSpec');
    return note;
  }
  if (label.kind === 'ambiguous') {
    const select = document.createElement('select');
    select.className = 'rl-spec rl-spec-ambiguous';
    select.tabIndex = -1;
    select.setAttribute('aria-label', t('spec.header.chooseLabel'));
    const prompt = new Option(t('spec.header.ambiguous', { count: String(label.options.length) }), '', true, true);
    prompt.disabled = true;
    select.append(prompt, ...label.options.map((option) => new Option(option.text, option.value)));
    select.addEventListener('change', () => view.state.facet(specLabelHandler)?.choose(index, select.value));
    return select;
  }
  const button = document.createElement('button');
  button.type = 'button';
  button.className = label.deprecated ? 'rl-spec rl-spec-matched rl-spec-deprecated' : 'rl-spec rl-spec-matched';
  button.tabIndex = -1;
  button.textContent = label.text;
  button.title = label.deprecated ? `${t('spec.header.showDocs')} (${t('spec.deprecated')})` : t('spec.header.showDocs');
  button.addEventListener('mousedown', (event) => event.preventDefault());
  button.addEventListener('click', () => view.state.facet(specLabelHandler)?.show(index));
  return button;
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
    readonly result: ResultChip | null,
    /** Characters of the line the chips float next to. */
    readonly lineChars: number,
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
      other.lineChars === this.lineChars &&
      other.blockedLine === this.blockedLine &&
      `${other.result?.tone}:${other.result?.text}` === `${this.result?.tone}:${this.result?.text}`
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
    }
    // The label says what the chip does (or why it cannot); the tooltip shows it to the mouse too.
    attachTooltip(button, () => button.getAttribute('aria-label'));
    const label = document.createElement('span');
    label.textContent = t('editor.send');
    const shortcut = document.createElement('kbd');
    shortcut.textContent = '⌘↵';
    button.append(iconElement('player-play', 11), label, shortcut);
    // Keep focus and cursor in the text, so the click does not move the active block.
    button.addEventListener('mousedown', (event) => event.preventDefault());
    button.addEventListener('click', () => sendSpan(view, currentSpan(view.state, this.index)));
    const head = document.createElement('span');
    head.className = 'rl-head';
    // Next to a long line the chips shorten; the theme reads the tier.
    head.dataset.tier = this.lineChars <= FULL_CHIPS_CHARS ? 'full' : 'compact';
    head.append(...(this.result ? [resultDom(this.result), button] : [button]));
    return head;
  }

  ignoreEvent(): boolean {
    return true;
  }
}

/** The spec route at the end of the request line, when the chips float on another line. */
class RouteLabel extends WidgetType {
  constructor(
    readonly index: number,
    readonly label: SpecLabel,
    /** Characters of the request line it floats next to. */
    readonly lineChars: number,
    /** The chips float on the same line and keep their room. */
    readonly sharesLine: boolean,
  ) {
    super();
  }

  eq(other: RouteLabel): boolean {
    return (
      other.index === this.index &&
      other.lineChars === this.lineChars &&
      other.sharesLine === this.sharesLine &&
      labelKey(other.label) === labelKey(this.label)
    );
  }

  toDOM(view: EditorView): HTMLElement {
    const route = document.createElement('span');
    route.className = 'rl-route';
    // What the line leaves is the most the route may take, and it is cut with an ellipsis.
    route.style.setProperty('--rl-line', String(this.lineChars));
    route.style.setProperty('--rl-shared', this.sharesLine ? '18rem' : '0px');
    route.append(specLabelDom(view, this.index, this.label));
    return route;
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

function buildDecorations(
  state: EditorState,
  spans: readonly CharSpan[],
  active: CharSpan | null,
  labels: ReadonlyMap<number, SpecLabel>,
  chips: ReadonlyMap<number, ResultChip>,
): DecorationSet {
  const ranges = spans.flatMap((span) => {
    const { chips: anchor, route } = headAnchors(state.doc, span);
    const label = labels.get(span.index) ?? null;
    const widget = new SendChip(span, span === active, chips.get(span.index) ?? null, anchor.chars);
    // The chips come first, so they float furthest to the right where the two share a line.
    const placed = [Decoration.widget({ widget, side: 1 }).range(anchor.pos)];
    if (label) placed.push(Decoration.widget({ widget: new RouteLabel(span.index, label, route.chars, route.pos === anchor.pos), side: 1 }).range(route.pos));
    return placed;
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
  create: () => ({ spans: [], active: null, labels: NO_LABELS, chips: NO_CHIPS, decorations: Decoration.none }),
  update(value, tr) {
    let spans = value.spans;
    let labels = value.labels;
    let chips = value.chips;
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
      if (effect.is(setSpecLabels)) labels = effect.value;
      if (effect.is(setResultChips)) chips = effect.value;
    }
    const active = requestAt(spans, tr.state.selection.main.head);
    if (spans === value.spans && labels === value.labels && chips === value.chips && active?.index === value.active?.index) return value;
    return { spans, active, labels, chips, decorations: buildDecorations(tr.state, spans, active, labels, chips) };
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

/** The request blocks now, in editor offsets; for completion. */
export function requestSpansOf(state: EditorState): readonly CharSpan[] {
  return state.field(blocksField, false)?.spans ?? [];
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
