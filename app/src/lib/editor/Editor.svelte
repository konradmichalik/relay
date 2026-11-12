<script lang="ts">
  import { defaultKeymap, history, historyKeymap, indentWithTab } from '@codemirror/commands';
  import { setDiagnostics } from '@codemirror/lint';
  import { searchKeymap } from '@codemirror/search';
  import { Annotation, Compartment, EditorState, type Extension } from '@codemirror/state';
  import { drawSelection, EditorView, highlightSpecialChars, keymap, lineNumbers } from '@codemirror/view';
  import { http } from '@relay/lang-http';
  import { methodColors } from './methods';
  import { onMount } from 'svelte';
  import { t } from '../i18n';
  import type { EditorProps } from '../views';
  import { cursorPosition, lintDiagnostics, minimalChange, requestSpans, revealPosition } from './blocks';
  import { curlPaste, pasteConverter } from './paste';
  import { activeRequest, requestBlocks, sendHandler, setRequestSpans } from './requestBlocks';
  import { relayTheme } from './theme';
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
    convertPaste,
  }: EditorProps = $props();

  let host: HTMLDivElement;
  let view: EditorView | undefined = $state();
  let keyboardFocus = $state(false);
  let pointerDown = false;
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
      variablePopover(),
      variableExplainer.of((offset, source) => explainVariable?.(offset, source) ?? Promise.resolve(null)),
      curlPaste(),
      pasteConverter.of((pasted) => convertPaste?.(pasted) ?? Promise.resolve(null)),
      keymap.of([...defaultKeymap, ...historyKeymap, ...searchKeymap, indentWithTab]),
      EditorView.contentAttributes.of({ 'aria-label': t('editor.label') }),
      editable.of(EditorState.readOnly.of(readOnly)),
      EditorView.updateListener.of((update) => {
        if (update.docChanged && !update.transactions.some((tr) => tr.annotation(external))) {
          onChange(update.state.doc.toString());
        }
        if (update.focusChanged) {
          keyboardFocus = update.view.hasFocus && !pointerDown;
          pointerDown = false;
        }
        reportActive(update.state);
        reportCursor(update.state);
      }),
      EditorView.domEventHandlers({
        mousedown: () => {
          pointerDown = true;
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
      effects: setRequestSpans.of(spans),
    });
  }

  onMount(() => {
    const created = new EditorView({
      parent: host,
      state: EditorState.create({ doc: text, extensions: extensions() }),
    });
    view = created;
    reportCursor(created.state);
    return () => created.destroy();
  });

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

  // Waits for an outline that knows the request, so a reveal sent with a file open still lands.
  $effect(() => {
    const target = reveal;
    if (!view || !target || target.seq === revealedSeq) return;
    const pos = revealPosition(requestSpans(outline, view.state.doc), target.index);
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

  .editor.keyboard :global(.cm-editor) {
    outline: 2px solid var(--action);
    outline-offset: -2px;
  }
</style>
