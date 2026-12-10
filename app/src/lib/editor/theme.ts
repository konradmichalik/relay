// Colours come only from CSS variables (tokens.css), so light and
// dark follow the system without a second theme.
import { HighlightStyle, syntaxHighlighting } from '@codemirror/language';
import type { Extension } from '@codemirror/state';
import { EditorView } from '@codemirror/view';
import { httpTags } from '@relay/lang-http';
import { tags } from '@lezer/highlight';

const highlightStyle = HighlightStyle.define([
  // No colour here: methods.ts sets `data-method`, coloured per method in base.css.
  { tag: [httpTags.readMethod, httpTags.writeMethod, httpTags.destructiveMethod], fontWeight: '600' },
  { tag: tags.special(tags.variableName), color: 'var(--variable)' },
  { tag: [tags.contentSeparator, tags.heading], color: 'var(--ink)', fontWeight: '600' },
  {
    tag: [
      tags.lineComment,
      tags.blockComment,
      tags.annotation,
      tags.labelName,
      tags.propertyName,
      tags.definition(tags.variableName),
      tags.meta,
      tags.operator,
      tags.processingInstruction,
    ],
    color: 'var(--muted)',
  },
  { tag: tags.string, color: 'var(--syntax-string)' },
  { tag: [tags.number, tags.bool, tags.null], color: 'var(--syntax-number)' },
  { tag: tags.invalid, color: 'var(--risk-text)' },
]);

const theme = EditorView.theme({
  '&': {
    height: '100%',
    background: 'var(--content)',
    color: 'var(--text)',
    fontSize: 'var(--text-code)',
  },
  '&.cm-focused': { outline: 'none' },
  '.cm-scroller': {
    fontFamily: 'var(--font-code)',
    lineHeight: 'calc(var(--text-code) * 2)',
  },
  '.cm-content': {
    // A flex item of the scroller: without this its automatic minimum is the min-content width,
    // which the floating block header (spec label plus two chips) pushes past the pane.
    minWidth: '0',
    padding: '12px 0',
    caretColor: 'var(--ink)',
    cursor: 'text',
    userSelect: 'text',
    WebkitUserSelect: 'text',
  },
  '.cm-line': { padding: '0 8px', marginRight: '8px' },
  '.cm-cursor, .cm-dropCursor': { borderLeftColor: 'var(--ink)' },
  '.cm-selectionBackground': { background: 'var(--line)' },
  '&.cm-focused > .cm-scroller > .cm-selectionLayer .cm-selectionBackground': {
    background: 'color-mix(in srgb, var(--action) 20%, transparent)',
  },
  // The active block paints an opaque surface on its lines, which would cover the selection layer
  // behind the text. Above the lines the translucent selection shows and the text stays readable.
  // CodeMirror's own rule is !important, so this one has to be as well.
  '.cm-selectionLayer': { zIndex: '1 !important' },
  '.cm-gutters': {
    background: 'var(--content)',
    color: 'var(--muted)',
    border: 'none',
    cursor: 'default',
  },
  '.cm-lineNumbers .cm-gutterElement': { padding: '0 4px 0 16px' },
  // The block under the cursor: one rounded surface drawn line by line, as on the board. The 2 px
  // `action` bar on its left edge marks the request Send will run ("Signal", docs/implementation.md §13).
  '.rl-block': {
    background: 'var(--raised)',
    boxShadow: 'inset 2px 0 0 var(--action), inset -1px 0 0 var(--line)',
  },
  '.rl-block-first': {
    borderTopLeftRadius: 'var(--radius-m)',
    borderTopRightRadius: 'var(--radius-m)',
    boxShadow: 'inset 2px 0 0 var(--action), inset -1px 0 0 var(--line), inset 0 1px 0 var(--line)',
  },
  '.rl-block-last': {
    borderBottomLeftRadius: 'var(--radius-m)',
    borderBottomRightRadius: 'var(--radius-m)',
    boxShadow: 'inset 2px 0 0 var(--action), inset -1px 0 0 var(--line), inset 0 -1px 0 var(--line)',
  },
  '.rl-block-first.rl-block-last': { boxShadow: 'inset 0 0 0 1px var(--line), inset 2px 0 0 var(--action)' },
  // The latest result of the request, in front of Send: a dot and "200 · 184 ms · 2/2".
  '.rl-result': {
    display: 'inline-flex',
    alignItems: 'center',
    gap: '6px',
    height: '20px',
    padding: '0 8px',
    borderRadius: '999px',
    boxShadow: 'inset 0 0 0 1px var(--line)',
    background: 'var(--content)',
    color: 'var(--text)',
    font: '400 var(--text-s)/20px var(--font-code)',
    whiteSpace: 'nowrap',
  },
  '.rl-result::before': { content: '""', width: '6px', height: '6px', borderRadius: '999px', background: 'var(--muted)' },
  '.rl-result-ok::before': { background: 'var(--ok)' },
  '.rl-result-risk::before': { background: 'var(--risk)' },
  // Right-aligned, so the chip sits in the same place in every block, clear of the request name.
  '.rl-send': {
    display: 'inline-flex',
    alignItems: 'center',
    gap: '5px',
    float: 'right',
    height: '20px',
    // Centres the 20px chip on the 24px code line.
    marginTop: '2px',
    marginLeft: '12px',
    marginRight: '4px',
    padding: '0 7px',
    border: 'none',
    borderRadius: 'var(--radius-s)',
    background: 'transparent',
    boxShadow: 'inset 0 0 0 1px var(--line)',
    color: 'var(--muted)',
    font: '600 var(--text-s)/1 var(--font-ui)',
    verticalAlign: 'middle',
    whiteSpace: 'nowrap',
    cursor: 'default',
  },
  // The chips float at the end of the first line of the block, at their own size.
  '.rl-head': {
    display: 'inline-flex',
    alignItems: 'center',
    gap: '8px',
    float: 'right',
    marginTop: '2px',
    marginRight: '4px',
  },
  // Send is always icon and shortcut, so the button looks the same in every block (the tooltip
  // and aria-label name it). Next to a long line the result chip shortens as well: the status
  // without time and count (the tooltip has them).
  '.rl-send > span': { display: 'none' },
  '.rl-head[data-tier="compact"] .rl-result-more': { display: 'none' },
  // The spec route, at the end of the request line. `--rl-line` is the length of that line in
  // characters (the font is monospace, so that many `ch`) and `--rl-shared` the room the chips keep
  // when they float on it too. What is left is the most the route may take; it is cut with an
  // ellipsis, down to nothing when the URL fills the line.
  '.rl-route': {
    display: 'block',
    float: 'right',
    maxWidth: 'max(0px, calc(100% - var(--rl-line, 0) * 1ch - 2rem - var(--rl-shared, 0px)))',
    marginTop: '2px',
    marginRight: '4px',
    overflow: 'hidden',
    textOverflow: 'ellipsis',
    whiteSpace: 'nowrap',
  },
  '.rl-route .rl-spec': { display: 'block', maxWidth: '100%' },
  '.rl-head .rl-send': { float: 'none', marginTop: '0', marginLeft: '0', marginRight: '0' },
  '.rl-spec': {
    minWidth: '0',
    maxWidth: '360px',
    overflow: 'hidden',
    textOverflow: 'ellipsis',
    whiteSpace: 'nowrap',
    font: '400 var(--text-s)/20px var(--font-code)',
    color: 'var(--muted)',
  },
  '.rl-spec-matched': {
    height: '20px',
    padding: '0 4px',
    border: 'none',
    borderRadius: 'var(--radius-s)',
    background: 'transparent',
    color: 'var(--text)',
    cursor: 'default',
  },
  '.rl-spec-matched:hover': { background: 'var(--selection)', color: 'var(--ink)' },
  '.rl-spec-deprecated': { textDecorationLine: 'line-through' },
  // "not in spec" is information, never an error: muted italic text, no warning colour.
  '.rl-spec-none': { fontStyle: 'italic' },
  '.rl-spec-ambiguous': {
    height: '20px',
    padding: '0 2px',
    border: '1px dashed var(--line)',
    borderRadius: 'var(--radius-s)',
    background: 'var(--content)',
    color: 'var(--text)',
  },
  // Plex has no ⌘ or ↵; the system font draws both on the same baseline as the label.
  '.rl-send kbd': { fontFamily: 'system-ui, -apple-system, sans-serif', fontWeight: '400', lineHeight: '1' },
  '.rl-send-active': {
    background: 'var(--action)',
    boxShadow: 'none',
    color: 'var(--on-action)',
  },
  '.rl-send-active kbd': { color: 'color-mix(in srgb, var(--on-action) 80%, var(--action))' },
  '.rl-send:not(.rl-send-active):hover': { color: 'var(--ink)' },
  // A block with a syntax error: the chip stays visible but never looks like the primary action.
  '.rl-send.rl-send-blocked, .rl-send.rl-send-blocked:hover': {
    background: 'transparent',
    boxShadow: 'inset 0 0 0 1px var(--line)',
    color: 'var(--muted)',
    textDecorationLine: 'line-through',
  },
  '.rl-send-blocked kbd': { color: 'var(--muted)' },
  '.cm-lintRange-error, .cm-lintRange-warning': {
    backgroundImage: 'none',
    textDecorationLine: 'underline',
    textDecorationStyle: 'wavy',
    textDecorationThickness: '1px',
    textUnderlineOffset: '3px',
  },
  '.cm-lintRange-error': { textDecorationColor: 'var(--risk)' },
  '.cm-lintRange-warning': { textDecorationColor: 'var(--warn)' },
  '.cm-lintPoint-error:after': { borderBottomColor: 'var(--risk)' },
  '.cm-lintPoint-warning:after': { borderBottomColor: 'var(--warn)' },
  // Portability hints never block a request, so they get a quieter dotted line, not a wavy one.
  '.cm-lintRange-hint': {
    backgroundImage: 'none',
    textDecorationLine: 'underline',
    textDecorationStyle: 'dotted',
    textDecorationColor: 'var(--muted)',
    textDecorationThickness: '1px',
    textUnderlineOffset: '3px',
  },
  '.cm-lintPoint-hint:after': { borderBottomColor: 'var(--muted)' },
  '.cm-tooltip': {
    background: 'var(--content)',
    border: '1px solid var(--line)',
    borderRadius: 'var(--radius-m)',
    color: 'var(--text)',
    font: 'var(--text-m)/1.5 var(--font-ui)',
  },
  '.rl-file-peek': { display: 'flex', alignItems: 'center', gap: '8px', padding: '6px 8px' },
  '.rl-file-peek button': {
    height: 'var(--control-height)',
    padding: '0 10px',
    border: '1px solid var(--line)',
    borderRadius: 'var(--radius-m)',
    background: 'var(--raised)',
    color: 'var(--ink)',
    font: 'inherit',
  },
  '.rl-file-peek kbd': { font: 'var(--text-s)/1 var(--font-ui)', color: 'var(--muted)' },
  '.cm-tooltip.cm-tooltip-autocomplete > ul': { fontFamily: 'var(--font-code)', fontSize: 'var(--text-code)', maxHeight: '16em' },
  '.cm-tooltip.cm-tooltip-autocomplete > ul > li': { padding: '2px 8px', lineHeight: '20px' },
  // The selected option is a filled row with a bar, not a colour change alone (as in the palette).
  '.cm-tooltip-autocomplete ul li[aria-selected]': {
    background: 'var(--selection)',
    color: 'var(--ink)',
    boxShadow: 'inset 2px 0 0 var(--action)',
  },
  '.cm-completionDetail': { marginLeft: '12px', fontFamily: 'var(--font-ui)', fontStyle: 'normal', color: 'var(--muted)' },
  '.cm-completionMatchedText': { textDecoration: 'none', fontWeight: '600' },
  '.cm-completionInfo': { padding: '6px 8px', maxWidth: '320px', fontFamily: 'var(--font-ui)' },
  '.cm-diagnostic': { padding: '4px 8px' },
  '.cm-diagnostic-error': { borderLeft: '3px solid var(--risk)' },
  '.cm-diagnostic-warning': { borderLeft: '3px solid var(--warn)' },
  '.cm-diagnostic-hint': { borderLeft: '3px solid var(--muted)' },
  '.cm-panels': { background: 'var(--bar)', color: 'var(--text)', borderColor: 'var(--line)' },
});

export function relayTheme(): Extension {
  return [theme, syntaxHighlighting(highlightStyle)];
}
