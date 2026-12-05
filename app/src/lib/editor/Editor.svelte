<script lang="ts">
  import { defaultKeymap, history, historyKeymap, indentWithTab, isolateHistory, redo, undo } from '@codemirror/commands';
  import { setDiagnostics } from '@codemirror/lint';
  import { searchKeymap } from '@codemirror/search';
  import { Annotation, Compartment, EditorState, type Extension } from '@codemirror/state';
  import { drawSelection, EditorView, highlightSpecialChars, keymap, lineNumbers } from '@codemirror/view';
  import { http } from '@relay/lang-http';
  import { methodColors } from './methods';
  import { onMount, untrack } from 'svelte';
  import { t } from '../i18n';
  import type { EditorProps } from '../views';
  import { cursorPosition, linePosition, lintDiagnostics, minimalChange, requestSpans, revealPosition } from './blocks';
  import { curlPaste, pasteConverter } from './paste';
  import { activeRequest, requestBlocks, sendHandler, setRequestSpans, setSpecLabels, setResultChips, specLabelHandler } from './requestBlocks';
  import { specCompletion, specSource } from './specCompletion';
  import { endpointRef, specLabels } from './specLabels';
  import type { EditorSpec } from '../views';
  import { relayTheme } from './theme';
  import { filePeek, fileReferenceOpener } from './filePeek';
  import { variableExplainer, variablePopover } from './variablePopover';

  let {
    path,
    text,
    outline,
    readOnly,
    onChange,
    onSend,
    onActiveRequest,
    reveal,
    onCursor,
    explainVariable,
    showFile,
    convertPaste,
    spec = null,
    results = undefined,
    insert = null,
  }: EditorProps = $props();

  // Read at completion and click time, so the latest matches and handlers always win.
  const liveSpec: EditorSpec = {
    get matches() {
      return spec?.matches ?? [];
    },
    get endpoints() {
      return spec?.endpoints ?? [];
    },
    docs: (operation) => spec?.docs(operation) ?? Promise.resolve(null),
    onShowDocs: (index) => spec?.onShowDocs(index),
    onChoose: (index, operation) => spec?.onChoose(index, operation),
  };
  // An insert already handled before this editor existed (another tab) must not be applied again.
  let insertedSeq: number | undefined = untrack(() => insert?.seq);

  let host: HTMLDivElement;
  let view: EditorView | undefined = $state();
  let keyboardFocus = $state(false);
  // The last input anywhere in the window: focus that follows a click (here, in the sidebar or the
  // palette) shows the caret only, focus that follows a key shows the ring.
  let lastInput: 'keyboard' | 'pointer' = 'pointer';
  let reportedActive: number | null | undefined;
  let reportedCursor = '';
  let revealedSeq: number | undefined;

  // Marks text pushed in from outside, so it is not echoed back through onChange.
  const external = Annotation.define<boolean>();
  const editable = new Compartment();

  function extensions(): Extension[] {
    return [
      lineNumbers(),
      highlightSpecialChars(),
      history(),
      drawSelection(),
      http(),
      relayTheme(),
      methodColors(),
      requestBlocks(),
      sendHandler.of((index) => onSend(index)),
      filePeek(),
      fileReferenceOpener.of((reference) => showFile?.(reference)),
      variablePopover(),
      variableExplainer.of((offset, source) => explainVariable?.(offset, source) ?? Promise.resolve(null)),
      specSource.of(liveSpec),
      specLabelHandler.of({ show: (index) => liveSpec.onShowDocs(index), choose: (index, value) => liveSpec.onChoose(index, endpointRef(value)) }),
      specCompletion(),
      curlPaste(),
      pasteConverter.of((pasted) => convertPaste?.(pasted) ?? Promise.resolve(null)),
      keymap.of([...defaultKeymap, ...historyKeymap, ...searchKeymap, indentWithTab]),
      EditorView.contentAttributes.of({ 'aria-label': t('editor.label') }),
      editable.of(EditorState.readOnly.of(readOnly)),
      EditorView.updateListener.of((update) => {
        if (update.docChanged && !update.transactions.some((tr) => tr.annotation(external))) {
          onChange(update.state.doc.toString());
        }
        reportActive(update.state);
        reportCursor(update.state);
      }),
      EditorView.lineWrapping,
      EditorView.domEventHandlers({
        focus: () => {
          keyboardFocus = lastInput === 'keyboard';
          return false;
        },
        blur: () => {
          keyboardFocus = false;
          return false;
        },
      }),
    ];
  }

  function reportActive(state: EditorState): void {
    const index = activeRequest(state);
    if (index === reportedActive) return;
    reportedActive = index;
    onActiveRequest?.(index);
  }

  function reportCursor(state: EditorState): void {
    const { line, column } = cursorPosition(state.doc, state.selection.main.head);
    const key = `${line}:${column}`;
    if (key === reportedCursor) return;
    reportedCursor = key;
    onCursor?.(line, column);
  }

  // Off-screen targets are centred; one already visible keeps the scroll position.
  function revealAt(target: EditorView, pos: number): void {
    const block = target.lineBlockAt(pos);
    const scroller = target.scrollDOM;
    const top = block.top + target.documentTop - scroller.getBoundingClientRect().top;
    const visible = top >= 0 && top + block.height <= scroller.clientHeight;
    target.dispatch({
      selection: { anchor: pos },
      effects: visible ? [] : EditorView.scrollIntoView(pos, { y: 'center' }),
    });
    target.focus();
  }

  function applyOutline(target: EditorView): void {
    const spans = requestSpans(outline, target.state.doc);
    target.dispatch(setDiagnostics(target.state, lintDiagnostics(outline, target.state.doc)), {
      effects: [setRequestSpans.of(spans), setSpecLabels.of(specLabels(spec?.matches ?? [])), setResultChips.of(results ?? new Map())],
    });
  }

  onMount(() => {
    const created = new EditorView({
      parent: host,
      state: EditorState.create({ doc: text, extensions: extensions() }),
    });
    view = created;
    reportCursor(created.state);
    const pointer = () => (lastInput = 'pointer');
    const keyboard = () => (lastInput = 'keyboard');
    window.addEventListener('pointerdown', pointer, true);
    window.addEventListener('keydown', keyboard, true);
    return () => {
      window.removeEventListener('pointerdown', pointer, true);
      window.removeEventListener('keydown', keyboard, true);
      created.destroy();
    };
  });

  // The form view (`form/EditorPane.svelte`) keeps this editor mounted and edits through it, so
  // form edits mark the tab dirty and undo like typing: one history step per form edit.
  export function applyEdit(next: string): void {
    if (!view) return;
    const change = minimalChange(view.state.doc.toString(), next);
    if (change) view.dispatch({ changes: change, userEvent: 'input.form', annotations: isolateHistory.of('full') });
  }

  /** The text as the editor holds it now, ahead of the `text` prop while a change is on its way up. */
  export function currentText(): string {
    return view ? view.state.doc.toString() : text;
  }

  export function undoEdit(): boolean {
    return view ? undo(view) : false;
  }

  export function redoEdit(): boolean {
    return view ? redo(view) : false;
  }

  /** Puts the cursor on request `index` without focus, so the active request follows the form. */
  export function selectRequest(index: number): void {
    if (!view) return;
    const pos = revealPosition(requestSpans(outline, view.state.doc), index);
    if (pos !== null) view.dispatch({ selection: { anchor: pos } });
  }

  /** "Edit in text": cursor and focus on a 1-based line. */
  export function revealLine(line: number): void {
    if (!view) return;
    const doc = view.state.doc;
    revealAt(view, doc.line(Math.max(1, Math.min(line, doc.lines))).from);
  }

  // A new file starts with a fresh state, so undo history never crosses files.
  let shownPath: string | undefined;
  $effect(() => {
    const current = path;
    if (!view || shownPath === current) return;
    if (shownPath !== undefined) {
      view.setState(EditorState.create({ doc: text, extensions: extensions() }));
      applyOutline(view);
    }
    shownPath = current;
  });

  // The same file reloaded from disk: replace only what differs, so the cursor stays put.
  $effect(() => {
    const next = text;
    if (!view) return;
    const change = minimalChange(view.state.doc.toString(), next);
    if (change) view.dispatch({ changes: change, annotations: external.of(true) });
  });

  $effect(() => {
    const locked = readOnly;
    view?.dispatch({ effects: editable.reconfigure(EditorState.readOnly.of(locked)) });
  });

  $effect(() => {
    void outline;
    if (view) applyOutline(view);
  });

  $effect(() => {
    const matches = spec?.matches ?? [];
    view?.dispatch({ effects: setSpecLabels.of(specLabels(matches)) });
  });

  $effect(() => {
    const chips = results ?? new Map();
    view?.dispatch({ effects: setResultChips.of(chips) });
  });

  // Palette "create request": the text goes to the end of the file, the cursor onto its request line.
  $effect(() => {
    const next = insert;
    if (!view || !next || next.seq === insertedSeq || readOnly) return;
    insertedSeq = next.seq;
    const doc = view.state.doc;
    const separator = doc.length === 0 ? '' : doc.sliceString(doc.length - 1) === '\n' ? '\n' : '\n\n';
    const from = doc.length + separator.length;
    const requestLine = next.text.split('\n').findIndex((line) => /^[A-Z]+\s/.test(line));
    const offset = next.text.split('\n').slice(0, Math.max(0, requestLine)).reduce((sum, line) => sum + line.length + 1, 0);
    view.dispatch({
      changes: { from: doc.length, insert: separator + next.text },
      selection: { anchor: from + offset },
      effects: EditorView.scrollIntoView(from + offset, { y: 'center' }),
    });
    view.focus();
  });

  // Waits for an outline that knows the request, so a reveal sent with a file open still lands.
  $effect(() => {
    const target = reveal;
    if (!view || !target || target.seq === revealedSeq) return;
    const pos =
      target.line === undefined
        ? revealPosition(requestSpans(outline, view.state.doc), target.index)
        : linePosition(view.state.doc, target.line, outline !== null);
    if (pos === null) return;
    revealedSeq = target.seq;
    revealAt(view, pos);
  });
</script>

<!-- The focus ring is for keyboard users only: a click into the text shows the caret instead. -->
<div class="editor" class:keyboard={keyboardFocus} bind:this={host}></div>

<style>
  .editor {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--content);
  }

  .editor :global(.cm-editor) {
    flex: 1;
    min-height: 0;
  }

  @media (prefers-reduced-motion: no-preference) {
    .editor :global(.rl-block) {
      transition: background-color var(--duration-fast) var(--ease);
    }
  }

  /* Forced colours drop box-shadow, so the bar that marks the active request needs a border. */
  @media (forced-colors: active) {
    .editor :global(.rl-block) {
      border-left: 2px solid Highlight;
    }
  }

  .editor.keyboard :global(.cm-editor) {
    outline: var(--focus-width) solid var(--action);
    outline-offset: calc(-1 * var(--focus-width));
  }
</style>
