<script lang="ts">
  // A read-only CodeMirror view for response bodies: folding for JSON, ⌘F search, and rendering
  // of only the visible lines, so large bodies stay fast (docs/benchmarks.md, M2-14). The peek at
  // a referenced file uses it too, with line numbers and the line a script error names.
  import { json as jsonLanguage } from '@codemirror/lang-json';
  import { codeFolding, foldGutter, foldKeymap, HighlightStyle, syntaxHighlighting } from '@codemirror/language';
  import { search, searchKeymap } from '@codemirror/search';
  import { Compartment, EditorState, type Extension } from '@codemirror/state';
  import { EditorView, keymap, lineNumbers } from '@codemirror/view';
  import { defaultKeymap } from '@codemirror/commands';
  import { tags } from '@lezer/highlight';
  import { onMount } from 'svelte';
  import { t } from '../i18n';
  import { bodyHover, bodySchema, type BodySchema } from './bodyHover';
  import { deviationHighlight, revealPointer, type BodyDeviation } from './deviations';
  import { hitsField } from './searchHits';

  let {
    text,
    language,
    wrap = false,
    schema = null,
    deviations = [],
    reveal = null,
    numbered = false,
    line = null,
    label = t('response.body.label'),
  }: {
    text: string;
    language: 'json' | 'plain';
    wrap?: boolean;
    /** The documented schema of a JSON body: hover and ⌘I describe its keys (concept §7.4). */
    schema?: BodySchema | null;
    /** Schema deviations of a JSON body, underlined at their JSON pointer. */
    deviations?: BodyDeviation[];
    /** Selects the field of `pointer`; a new `seq` reveals the same pointer again. */
    reveal?: { pointer: string; seq: number } | null;
    /** Line numbers in the gutter, for text that checks and errors refer to by line. */
    numbered?: boolean;
    /** 1-based line to select and scroll to when the view opens. */
    line?: number | null;
    /** What a screen reader calls the text. */
    label?: string;
  } = $props();

  // The docs arrive after the body, so the schema is swapped in without rebuilding the view.
  const documented = new Compartment();
  const deviating = new Compartment();

  let host: HTMLDivElement;
  let view: EditorView | null = null;
  // The text in the view; comparing against it avoids reading a large document back.
  let shown = '';

  const highlight = HighlightStyle.define([
    { tag: tags.propertyName, color: 'var(--syntax-key)' },
    { tag: tags.string, color: 'var(--syntax-string)' },
    { tag: [tags.number, tags.bool, tags.null], color: 'var(--syntax-number)' },
  ]);

  const theme = EditorView.theme({
    '&': { color: 'var(--text)', backgroundColor: 'transparent', fontSize: 'var(--text-m)' },
    '&.cm-focused': { outline: 'none' },
    '.cm-scroller': { fontFamily: 'var(--font-code)', lineHeight: '20px', overflow: 'visible' },
    '.cm-content': { padding: '12px 0', caretColor: 'var(--ink)' },
    '.cm-line': { padding: '0 16px 0 4px' },
    '.cm-gutters': { backgroundColor: 'transparent', border: 'none', color: 'var(--muted)' },
    '.cm-foldGutter .cm-gutterElement': { padding: '0 0 0 8px', cursor: 'default' },
    '.cm-foldPlaceholder': { backgroundColor: 'var(--raised)', border: '1px solid var(--line)', color: 'var(--muted)' },
    '.cm-selectionBackground, &.cm-focused .cm-selectionBackground': { backgroundColor: 'var(--selection, rgba(61, 95, 232, 0.18))' },
    '.cm-searchMatch': { backgroundColor: 'color-mix(in srgb, var(--warn) 30%, transparent)' },
    '.cm-searchMatch-selected': { backgroundColor: 'color-mix(in srgb, var(--warn) 55%, transparent)' },
    // The hits of the field in the tab bar: all in the same yellow, the current one stronger.
    '.rl-hit': { backgroundColor: 'color-mix(in srgb, var(--warn) 30%, transparent)' },
    '.rl-hit-current': { backgroundColor: 'color-mix(in srgb, var(--warn) 55%, transparent)', outline: '1px solid var(--warn)' },
    '.cm-panels': { backgroundColor: 'var(--bar)', color: 'var(--text)', borderColor: 'var(--line)' },
    '.cm-panels-top': { borderBottom: '1px solid var(--line)' },
    '.cm-search': {
      display: 'flex',
      flexWrap: 'wrap',
      alignItems: 'center',
      gap: '6px',
      padding: '6px 12px',
      fontFamily: 'var(--font-ui)',
      fontSize: 'var(--text-s)',
    },
    '.cm-search br': { display: 'none' },
    // `.cm-panel.cm-search` matches CodeMirror's own selectors, which set labels to 80%.
    '.cm-panel.cm-search label': { display: 'inline-flex', alignItems: 'center', gap: '4px', color: 'var(--muted)', fontSize: 'inherit' },
    '.cm-panel.cm-search input[type=checkbox]': { margin: '0' },
    '.cm-panel.cm-search .cm-textfield': { flex: '1 1 120px', minWidth: '0' },
    '.cm-textfield': {
      height: '24px',
      margin: '0',
      padding: '0 6px',
      border: '1px solid var(--line)',
      borderRadius: 'var(--radius-s)',
      backgroundColor: 'var(--content)',
      color: 'var(--ink)',
      fontFamily: 'var(--font-code)',
      fontSize: 'inherit',
    },
    '.cm-button': {
      height: '24px',
      margin: '0',
      padding: '0 8px',
      border: 'none',
      borderRadius: 'var(--radius-s)',
      backgroundColor: 'transparent',
      backgroundImage: 'none',
      boxShadow: 'inset 0 0 0 1px var(--line)',
      color: 'var(--text)',
      fontFamily: 'inherit',
      fontSize: 'inherit',
    },
    '.cm-button:hover': { color: 'var(--ink)' },
    '.cm-tooltip': {
      background: 'var(--content)',
      border: '1px solid var(--line)',
      borderRadius: 'var(--radius-m)',
      color: 'var(--text)',
      boxShadow: '0 6px 18px rgb(20 23 28 / 14%)',
    },
    '.rl-field': { display: 'flex', flexDirection: 'column', gap: '2px', maxWidth: '380px', padding: '8px 10px', font: 'var(--text-m)/1.5 var(--font-ui)' },
    '.rl-field-name': { font: '600 var(--text-code)/1.5 var(--font-code)', color: 'var(--ink)' },
    '.rl-field-type': { fontFamily: 'var(--font-code)', fontSize: 'var(--text-s)', color: 'var(--text)' },
    '.rl-field-text': { color: 'var(--text)' },
    '.rl-field-source': { fontSize: 'var(--text-s)', color: 'var(--muted)' },
    // Wavy underline plus the message as title: deviations are not marked by colour alone.
    '.rl-deviation': { textDecoration: 'underline wavy', textUnderlineOffset: '3px', textDecorationColor: 'var(--warn-text)' },
    // Dotted underline, not colour: undocumented keys stay recognisable in forced colours too.
    '.rl-undocumented': { textDecoration: 'underline dotted', textUnderlineOffset: '3px', textDecorationColor: 'var(--muted)' },
    '.cm-panel.cm-search [name=close]': { position: 'static', order: '99', padding: '0 4px', color: 'var(--muted)', fontSize: 'var(--text-m)' },
  });

  // CodeMirror's own labels for the search panel and folding, in the app's language.
  const phrases = EditorState.phrases.of({
    Find: t('response.search.find'),
    next: t('response.search.next'),
    previous: t('response.search.previous'),
    all: t('response.search.all'),
    'match case': t('response.search.matchCase'),
    regexp: t('response.search.regexp'),
    'by word': t('response.search.byWord'),
    close: t('response.search.close'),
    'current match': t('response.search.currentMatch'),
    'on line': t('response.search.onLine'),
    'Fold line': t('response.body.fold'),
    'Unfold line': t('response.body.unfold'),
    'Folded lines': t('response.body.folded'),
    'Unfolded lines': t('response.body.unfolded'),
    'folded code': t('response.body.foldedCode'),
    unfold: t('response.body.unfold'),
  });

  function extensions(): Extension[] {
    const shared: Extension[] = [
      EditorState.readOnly.of(true),
      phrases,
      theme,
      search({ top: true }),
      hitsField,
      keymap.of([...searchKeymap, ...foldKeymap, ...defaultKeymap]),
      EditorView.contentAttributes.of({ 'aria-label': label }),
    ];
    if (wrap) shared.push(EditorView.lineWrapping);
    if (numbered) shared.push(lineNumbers());
    if (language === 'json') {
      shared.push(
        jsonLanguage(),
        syntaxHighlighting(highlight),
        bodyHover(),
        documented.of(bodySchema.of(schema)),
        deviating.of(deviationHighlight(deviations)),
        codeFolding(),
        foldGutter({
          markerDOM: (open) => {
            const marker = document.createElement('span');
            marker.textContent = open ? '⌄' : '›';
            marker.setAttribute('aria-label', t(open ? 'response.body.fold' : 'response.body.unfold'));
            return marker;
          },
        }),
      );
    }
    return shared;
  }

  onMount(() => {
    shown = text;
    view = new EditorView({ state: EditorState.create({ doc: text, extensions: extensions() }), parent: host });
    if (line !== null && line >= 1 && line <= view.state.doc.lines) {
      const at = view.state.doc.line(line);
      view.dispatch({ selection: { anchor: at.from, head: at.to }, effects: EditorView.scrollIntoView(at.from, { y: 'center' }) });
    }
    return () => view?.destroy();
  });

  $effect(() => {
    const next = schema;
    if (view && language === 'json') view.dispatch({ effects: documented.reconfigure(bodySchema.of(next)) });
  });

  $effect(() => {
    const next = deviations;
    if (view && language === 'json') view.dispatch({ effects: deviating.reconfigure(deviationHighlight(next)) });
  });

  $effect(() => {
    const target = reveal;
    if (view && target && language === 'json') revealPointer(view, target.pointer);
  });

  $effect(() => {
    const next = text;
    if (view && next !== shown) {
      shown = next;
      view.dispatch({ changes: { from: 0, to: view.state.doc.length, insert: next } });
    }
  });
</script>

<div class="code-view rl-in" bind:this={host}></div>
