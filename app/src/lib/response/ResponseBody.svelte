<script lang="ts">
  import { untrack } from 'svelte';
  import { t } from '../i18n';
  import type { MessageKey } from '../i18n';
  import BodyContent from './BodyContent.svelte';
  import { bodyKind, headerValue, viewsFor, type BodyView } from './contentType';
  import { DISPLAY_LIMIT, decodeText, formatSize } from './format';
  import { statusLine } from './status';
  import DocsView from '../spec/DocsView.svelte';
  import DiffView from './DiffView.svelte';
  import ResponseSearch from './ResponseSearch.svelte';
  import type { DiffTab } from './diff';
  import { jsonContent, responseFor } from '../spec/schema';
  import type { SpecView } from '../views';
  import type { BodySchema } from './bodyHover';
  import type { BodyDeviation } from './deviations';
  import Icon from '../icons/Icon.svelte';
  import { tooltip } from '../ui/tooltip';

  let {
    status,
    headers,
    bodyUrl,
    bodyTruncated,
    onSave = null,
    spec = null,
    deviations = [],
    reveal = null,
    diff = null,
    onReveal,
  }: {
    status: number;
    headers: [string, string][];
    bodyUrl: string | null;
    /** History stored only the start of the body. */
    bodyTruncated: boolean;
    /** Opens the save dialog; `null` hides the action. */
    onSave?: (() => void) | null;
    /** Spec docs of the request: adds the Docs tab and the body hover. */
    spec?: SpecView | null;
    /** Schema deviations, underlined in the JSON body. */
    deviations?: BodyDeviation[];
    /** A deviation to show: switches to the JSON body and selects its field. */
    reveal?: { pointer: string; seq: number } | null;
    /** Adds the Diff tab: this response compared with an earlier one of the same request. */
    diff?: DiffTab | null;
    /** A path in the Diff tab asked to be shown in the body. */
    onReveal?: (pointer: string) => void;
  } = $props();

  type Tab = 'body' | 'header' | 'raw' | 'docs' | 'diff';
  const BASE_TABS: { id: Tab; label: MessageKey }[] = [
    { id: 'body', label: 'response.tab.body' },
    { id: 'header', label: 'response.tab.header' },
    { id: 'raw', label: 'response.tab.raw' },
  ];
  const TABS = $derived<{ id: Tab; label: MessageKey }[]>([
    ...BASE_TABS,
    ...(spec ? [{ id: 'docs' as const, label: 'response.tab.docs' as const }] : []),
    ...(diff ? [{ id: 'diff' as const, label: 'response.tab.diff' as const }] : []),
  ]);
  // The schema the spec documents for this status, for the hover in the JSON body.
  const schema = $derived.by<BodySchema | null>(() => {
    const documented = spec?.bodyDocs ? responseFor(spec.bodyDocs.responses, status) : null;
    const media = documented ? jsonContent(documented.content) : null;
    return media?.schema && documented ? { schema: media.schema, name: media.schemaName, status: documented.status } : null;
  });
  const VIEW_LABELS: Record<BodyView, MessageKey> = {
    json: 'response.view.json',
    text: 'response.view.text',
    source: 'response.view.source',
    preview: 'response.view.preview',
    info: 'response.view.info',
    hex: 'response.view.hex',
  };

  const id = $props.id();
  let chosenTab = $state<Tab>(untrack(() => (diff?.open ? 'diff' : 'body')));
  // Only the user's choice decides what the next response opens with; a tab that disappears does not.
  function choose(next: Tab): void {
    chosenTab = next;
    untrack(() => diff?.onOpen(next === 'diff'));
  }
  // A tab that disappeared (no spec any more) falls back to the body.
  const tab = $derived(TABS.some((item) => item.id === chosenTab) ? chosenTab : 'body');
  // Only requests made after this panel appeared switch the tab. The spec can arrive after the
  // body (matching is debounced), so its first value is the baseline, never a request.
  let seenDocsRequest: number | null = untrack(() => spec?.docsRequest ?? null);
  $effect(() => {
    const request = spec?.docsRequest;
    if (request === undefined) return;
    if (seenDocsRequest !== null && request !== seenDocsRequest) choose('docs');
    seenDocsRequest = request;
  });
  let chosenView = $state<BodyView | null>(null);
  let bytes = $state.raw<Uint8Array | null>(null);
  let loadFailed = $state(false);

  // A derived compares by value: a new `shown` object with the same URL must not fetch again.
  const currentUrl = $derived(bodyUrl);

  $effect(() => {
    const url = currentUrl;
    bytes = null;
    loadFailed = false;
    chosenView = null;
    if (url === null) {
      bytes = new Uint8Array();
      return;
    }
    let current = true;
    fetch(url)
      .then((response) => {
        if (!response.ok) {
          throw new Error(`HTTP ${response.status}`);
        }
        return response.arrayBuffer();
      })
      .then((buffer) => {
        if (current) {
          bytes = new Uint8Array(buffer);
        }
      })
      .catch(() => {
        if (current) {
          loadFailed = true;
        }
      });
    return () => {
      current = false;
    };
  });

  $effect(() => {
    if (!reveal) return;
    choose('body');
    chosenView = 'json';
  });

  const contentType = $derived(headerValue(headers, 'content-type'));
  const kind = $derived(bytes ? bodyKind(contentType, bytes) : null);
  const views = $derived(kind ? viewsFor(kind) : []);
  const view = $derived(chosenView && views.includes(chosenView) ? chosenView : views[0]);
  const raw = $derived.by(() => {
    const head = [`HTTP/1.1 ${statusLine(status)}`, ...headers.map(([name, value]) => `${name}: ${value}`)].join('\n');
    if (!bytes || bytes.length === 0) {
      return { value: head, truncated: false };
    }
    if (kind === 'image' || kind === 'binary') {
      return { value: `${head}\n\n${t('response.raw.binary', { size: formatSize(bytes.length) })}`, truncated: false };
    }
    const body = decodeText(bytes);
    return { value: `${head}\n\n${body.value}`, truncated: body.truncated };
  });

  function onTabKey(event: KeyboardEvent, index: number): void {
    const step = event.key === 'ArrowRight' ? 1 : event.key === 'ArrowLeft' ? -1 : 0;
    if (step === 0) {
      return;
    }
    event.preventDefault();
    const next = TABS[(index + step + TABS.length) % TABS.length];
    choose(next.id);
    document.getElementById(`${id}-tab-${next.id}`)?.focus();
  }
</script>

<div class="tabs">
  <!-- Only tabs may sit in a tablist; the view switcher and Save follow it. -->
  <div class="tablist" role="tablist" aria-label={t('response.tab.label')}>
    {#each TABS as item, index (item.id)}
      <button
        type="button"
        role="tab"
        id="{id}-tab-{item.id}"
        aria-selected={tab === item.id}
        aria-controls="{id}-panel"
        tabindex={tab === item.id ? 0 : -1}
        onclick={() => choose(item.id)}
        onkeydown={(event) => onTabKey(event, index)}
        >{t(item.label)}{#if item.id === 'header' && headers.length > 0}<span class="count" aria-hidden="true">{headers.length}</span>{/if}</button
      >
    {/each}
  </div>
  {#if tab === 'body' && (view === 'json' || view === 'text' || view === 'source')}
    <ResponseSearch watch={`${currentUrl}:${view}`} />
  {/if}
  {#if tab === 'body' && views.length > 1 && view}
    <select
      class="switcher"
      aria-label={t('response.view.label', { type: contentType ?? '–' })}
      use:tooltip={t('response.view.hint')}
      value={view}
      onchange={(event) => (chosenView = event.currentTarget.value as BodyView)}
    >
      {#each views as option (option)}
        <option value={option}>{t(VIEW_LABELS[option])}</option>
      {/each}
    </select>
  {/if}
  {#if onSave && bytes && bytes.length > 0}
    <button type="button" class="save" aria-label={t('response.save')} use:tooltip={t('response.save')} onclick={onSave}>
      <Icon name="download" size={12} />
      <span class="save-label">{t('response.save.short')}</span>
    </button>
  {/if}
</div>

<div class="panel" role="tabpanel" id="{id}-panel" aria-labelledby="{id}-tab-{tab}" tabindex="0">
  {#if bodyTruncated && tab !== 'header' && tab !== 'docs' && tab !== 'diff'}
    <p class="notice">{t('response.body.historyTruncated')}</p>
  {/if}
  {#if tab === 'docs' && spec}
    <DocsView match={spec.match} docs={spec.docs} onChoose={spec.onChoose} />
  {:else if tab === 'diff' && diff}
    <DiffView source={diff.source} {onReveal} />
  {:else if tab === 'header'}
    <table class="headers selectable">
      <tbody>
        {#each headers as [name, value], index (index)}
          <tr><th scope="row">{name}</th><td>{value}</td></tr>
        {/each}
      </tbody>
    </table>
  {:else if loadFailed}
    <p class="message">{t('response.body.loadFailed')}</p>
  {:else if !bytes}
    <p class="message">{t('response.body.loading')}</p>
  {:else if tab === 'raw'}
    {#if raw.truncated}<p class="notice">{t('response.body.truncated', { shown: formatSize(DISPLAY_LIMIT), total: formatSize(bytes.length) })}</p>{/if}
    <pre class="raw selectable">{raw.value}</pre>
  {:else if kind === 'empty' || !kind || !view}
    <p class="message">{t('response.body.empty')}</p>
  {:else}
    <BodyContent {bytes} {kind} {view} {contentType} {schema} {deviations} {reveal} onView={(next) => (chosenView = next)} />
  {/if}
</div>

<style>
  .tabs {
    container-type: inline-size;
    flex: 0 0 var(--bar-height);
    display: flex;
    align-items: center;
    gap: 4px;
    padding: 0 8px;
    border-bottom: 1px solid var(--line);
  }

  /* A segmented control, as on the Signal boards: the selected tab is a raised chip. */
  .tablist {
    display: flex;
    align-items: center;
    gap: 2px;
    padding: 2px;
    border-radius: var(--radius-m);
    background: var(--selection);
  }

  [role='tab'] {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 22px;
    padding: 0 10px;
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    color: var(--muted);
    font-size: var(--text-m);
  }

  [role='tab'][aria-selected='true'] {
    background: var(--content);
    color: var(--ink);
    font-weight: 600;
    box-shadow: 0 0 0 1px var(--line);
  }

  .count {
    color: var(--muted);
    font-size: var(--text-s);
    font-weight: 400;
  }

  .switcher,
  .save {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    align-self: center;
    height: 24px;
    margin-left: auto;
    padding: 0 4px;
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    font-size: var(--text-m);
    color: var(--text);
  }

  .switcher + .save {
    margin-left: 0;
  }

  .save {
    padding: 0 8px;
    white-space: nowrap;
  }

  .save:hover {
    background: var(--selection);
  }

  /* A narrow card has no room for the word: the icon stays, the full name is its label and tooltip. */
  @container (max-width: 520px) {
    .save-label {
      display: none;
    }
  }

  .panel {
    flex: 1;
    min-height: 0;
    display: flex;
    flex-direction: column;
    overflow: auto;
  }

  .notice {
    margin: 0;
    padding: 6px 16px;
    border-bottom: 1px solid var(--line);
    background: var(--raised);
    font-size: var(--text-s);
    color: var(--muted);
  }

  .message {
    margin: 0;
    padding: 12px 16px;
    color: var(--muted);
    font-size: var(--text-m);
  }

  .headers {
    border-collapse: collapse;
    margin: 8px 16px;
    font-family: var(--font-code);
    font-size: var(--text-m);
    line-height: 20px;
  }

  th {
    padding: 0 16px 0 0;
    text-align: left;
    vertical-align: top;
    font-weight: 400;
    color: var(--muted);
    white-space: nowrap;
  }

  td {
    color: var(--ink);
    overflow-wrap: anywhere;
  }

  .raw {
    margin: 0;
    padding: 12px 16px;
    font-family: var(--font-code);
    font-size: var(--text-m);
    line-height: 20px;
    color: var(--text);
    white-space: pre-wrap;
    overflow-wrap: anywhere;
  }

  /* Forced colours drop backgrounds and shadows; a system-colour line keeps the state visible. */
  @media (forced-colors: active) {
    [role='tab'][aria-selected='true'] {
      border-bottom: 2px solid Highlight;
    }
  }
</style>
