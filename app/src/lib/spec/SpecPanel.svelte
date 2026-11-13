<script lang="ts">
  // The API spec itself (concept §7), in place of the response panel like the variables and the
  // runner: every operation of one spec with a search, and the docs of the one you open. The
  // settings of the specs are one click away, but not what a click on a spec leads to.
  import { onMount, tick } from 'svelte';
  import { t } from '../i18n';
  import Icon from '../icons/Icon.svelte';
  import type { OperationRef, RequestSpecMatch, SpecEndpoint } from '../ipc/spec-contract';
  import { methodColor } from '../response/status';
  import PanelHeader from '../shell/PanelHeader.svelte';
  import type { AppState } from '../state/app.svelte';
  import { refKey } from '../state/spec.svelte';
  import { tooltip } from '../ui/tooltip';
  import DocsView from './DocsView.svelte';

  let { app, onBack }: { app: AppState; onBack: () => void } = $props();

  const specs = $derived(app.specs);
  const screen = $derived(specs.screen);
  const spec = $derived(specs.overview?.specs.find((candidate) => candidate.id === screen?.specId) ?? null);
  const endpoints = $derived(specs.endpoints.filter((endpoint) => endpoint.specId === screen?.specId));
  const withoutRequest = $derived(new Set((specs.coverage?.uncovered ?? []).map(refKey)));
  const selected = $derived.by(() => {
    const ref = screen?.selected;
    return ref ? (endpoints.find((endpoint) => refKey(endpoint) === refKey(ref)) ?? null) : null;
  });
  const docs = $derived(specs.docsOf(selected));
  const match = $derived<RequestSpecMatch | null>(selected ? { index: 0, key: '', kind: 'matched', operation: selected, chosen: false, candidates: [] } : null);

  let query = $state('');
  const rows = $derived.by(() => {
    const needle = query.trim().toLowerCase();
    const matches = (endpoint: SpecEndpoint): boolean =>
      needle === '' || [endpoint.method, endpoint.path, endpoint.summary, endpoint.operationId].some((field) => field?.toLowerCase().includes(needle));
    return endpoints.filter(matches);
  });

  const title = $derived(spec?.title ?? spec?.id ?? '');
  const count = $derived(endpoints.length === 1 ? t('spec.settings.operation') : t('spec.settings.operations', { count: String(endpoints.length) }));
  const meta = $derived([spec?.apiVersion, count].filter(Boolean).join(' · '));

  $effect(() => {
    if (selected) void specs.loadDocs(selected);
  });

  let search: HTMLInputElement | undefined = $state();
  let backToList: HTMLButtonElement | undefined = $state();
  let list: HTMLElement | undefined = $state();
  onMount(() => search?.focus());

  /** Opens an operation or, with `null`, goes back to the list and puts the focus on the row left. */
  const open = (ref: OperationRef | null): void => {
    const left = screen?.selected ?? null;
    specs.selectOperation(ref);
    void tick().then(() => {
      if (ref) {
        backToList?.focus();
        return;
      }
      const row = left ? list?.querySelector<HTMLElement>(`[data-key="${CSS.escape(refKey(left))}"]`) : null;
      (row ?? search)?.focus();
    });
  };

  /** ⎋ steps back one level, like the variables screen: the docs to the list, a search to empty. */
  function onKey(event: KeyboardEvent): void {
    if (event.key !== 'Escape') return;
    if (selected) {
      event.preventDefault();
      open(null);
    } else if (query !== '') {
      event.preventDefault();
      query = '';
    }
  }
</script>

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<div class="spec" role="region" aria-label={t('spec.screen.label')} onkeydown={onKey}>
  <PanelHeader backText={t('spec.screen.back')} backLabel={t('spec.screen.back.label')} heading={title} {onBack}>
    <p class="meta">{meta}</p>
    <button type="button" class="icon" aria-label={t('spec.screen.settings')} use:tooltip={t('spec.screen.settings')} onclick={() => void app.settings.show('workspace')}>
      <Icon name="settings" size={14} />
    </button>
  </PanelHeader>

  {#if !spec}
    <div class="state"><p>{t('spec.screen.gone')}</p></div>
  {:else if spec.state === 'invalid'}
    <div class="state" role="alert">
      <h3>{t('spec.settings.invalid')}</h3>
      <p>{spec.problems[0]?.message ?? ''}</p>
    </div>
  {:else if selected && match}
    <div class="detail-bar">
      <button type="button" class="link" bind:this={backToList} onclick={() => open(null)}>
        <span aria-hidden="true">‹</span>
        {t('spec.screen.all')}
      </button>
      <button type="button" class="create" use:tooltip={t('spec.coverage.create', { endpoint: `${selected.method} ${selected.path}` })} onclick={() => void app.createRequest(selected)}>
        <Icon name="plus" size={13} />{t('spec.screen.create')}
      </button>
    </div>
    <div class="scroll">
      <DocsView {match} {docs} onChoose={() => {}} />
    </div>
  {:else}
    <div class="toolbar">
      <label class="search">
        <span class="visually-hidden">{t('spec.screen.search')}</span>
        <Icon name="search" size={14} />
        <input type="search" bind:this={search} bind:value={query} placeholder={t('spec.screen.search.placeholder')} spellcheck="false" />
      </label>
    </div>
    <div class="scroll">
      {#if rows.length === 0}
        <div class="state" role="status"><p>{t('spec.screen.none')}</p></div>
      {:else}
        <ul class="list" bind:this={list}>
          {#each rows as endpoint (refKey(endpoint))}
            <li>
              <button type="button" class="row" data-key={refKey(endpoint)} onclick={() => open({ specId: endpoint.specId, method: endpoint.method, path: endpoint.path })}>
                <span class="method" data-method={methodColor(endpoint.method)}>{endpoint.method}</span>
                <span class="text">
                  <span class="path" class:deprecated={endpoint.deprecated}>{endpoint.path}</span>
                  {#if endpoint.summary}<span class="summary">{endpoint.summary}</span>{/if}
                </span>
                {#if withoutRequest.has(refKey(endpoint))}
                  <span class="gap" aria-hidden="true">●</span><span class="visually-hidden">{t('spec.screen.noRequest')}</span>
                {/if}
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    </div>
  {/if}
</div>

<style>
  .spec {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--content);
  }

  .meta {
    flex: 0 1 auto;
    min-width: 0;
    margin: 0;
    overflow: hidden;
    color: var(--text);
    font-family: var(--font-code);
    font-size: var(--text-s);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  button.icon {
    flex: 0 0 auto;
    display: inline-flex;
    align-items: center;
    justify-content: center;
    width: var(--control-height);
    height: var(--control-height);
    margin-left: auto;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
  }

  .toolbar,
  .detail-bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 8px 16px;
    border-bottom: 1px solid var(--line);
  }

  .detail-bar {
    justify-content: space-between;
  }

  .search {
    position: relative;
    flex: 1;
    display: flex;
    align-items: center;
    min-width: 0;
  }

  .search :global(.icon) {
    position: absolute;
    left: 8px;
    color: var(--muted);
    pointer-events: none;
  }

  .search input {
    flex: 1;
    min-width: 0;
    height: var(--control-height);
    padding: 0 6px 0 28px;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--content);
    color: var(--ink);
    font-size: var(--text-m);
  }

  .scroll {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }

  .list {
    margin: 0;
    padding: 4px 8px 12px;
    list-style: none;
  }

  .row {
    display: flex;
    align-items: baseline;
    gap: 10px;
    width: 100%;
    min-height: 36px;
    padding: 6px 8px;
    border: 0;
    border-radius: var(--radius-m);
    background: transparent;
    color: var(--ink);
    text-align: left;
  }

  .row:hover {
    background: var(--selection);
  }

  .method {
    flex: 0 0 calc(7ch + 4px);
    font-family: var(--font-code);
    font-size: var(--text-s);
    font-weight: 600;
  }

  .text {
    flex: 1;
    min-width: 0;
    display: flex;
    flex-direction: column;
    gap: 1px;
  }

  .path {
    overflow-wrap: anywhere;
    font-family: var(--font-code);
    font-size: var(--text-m);
  }

  .path.deprecated {
    text-decoration: line-through;
  }

  .summary {
    color: var(--muted);
    font-size: var(--text-s);
  }

  .gap {
    flex: 0 0 auto;
    color: var(--muted);
    font-size: var(--text-s);
  }

  .link,
  .create {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    height: 24px;
    padding: 0 8px;
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    color: var(--ink);
    font-size: var(--text-m);
  }

  .create {
    border: 1px solid var(--line);
    background: var(--content);
  }

  .state {
    padding: 16px;
    color: var(--text);
  }

  .state h3 {
    margin: 0 0 4px;
    color: var(--ink);
    font-size: var(--text-m);
  }

  .state p {
    margin: 0;
  }

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
