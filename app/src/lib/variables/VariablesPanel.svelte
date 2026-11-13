<script lang="ts">
  // The variables screen (concept §6.8 "provenance view"): in place of the response panel, like
  // the runner, so the editor stays beside it for "open definition". ⎋ or "‹ Response" returns.
  import { onMount, untrack } from 'svelte';
  import { t } from '../i18n';
  import type { AppState } from '../state/app.svelte';
  import { decidingKinds, isMissing, visibleEntries, type VariableFilter } from '../state/variables';
  import VariableRow from './VariableRow.svelte';
  import { tooltip } from '../ui/tooltip';

  let { app, onBack }: { app: AppState; onBack: () => void } = $props();

  const store = $derived(app.variables);
  const environments = $derived(app.workspace.workspace?.environments ?? []);
  const environment = $derived(app.workspace.environmentName);
  const active = $derived(app.tabs.active);
  const rows = $derived(visibleEntries(store.entries, store.query, store.filter));
  const kinds = $derived(decidingKinds(store.entries));
  const missingCount = $derived(store.entries.filter(isMissing).length);
  const hasGlobals = $derived(store.entries.some((entry) => entry.source?.kind === 'global' || entry.overrides.some((s) => s.kind === 'global')));
  const summary = $derived(
    [
      store.entries.length === 1 ? t('variables.countOne') : t('variables.count', { count: String(store.entries.length) }),
      missingCount === 0 ? null : missingCount === 1 ? t('variables.missingOne') : t('variables.missingCount', { count: String(missingCount) }),
    ]
      .filter((part) => part !== null)
      .join(' · '),
  );

  // Edits, another file, another environment or a finished send can change any row; typing is
  // debounced so the overview is not rebuilt per keystroke.
  $effect(() => {
    void [active?.path, environment, active?.loaded, active?.response.kind];
    untrack(() => void store.reload());
  });
  let seenText: string | undefined;
  $effect(() => {
    const text = active?.text;
    const edited = seenText !== undefined && text !== seenText;
    seenText = text;
    if (!edited) return;
    const timer = setTimeout(() => void store.reload(), 300);
    return () => clearTimeout(timer);
  });

  async function copy(location: string): Promise<void> {
    try {
      await navigator.clipboard.writeText(location);
      app.toasts.show({ tone: 'info', title: t('variables.copied', { location }), actions: [] });
    } catch {
      app.toasts.show({ tone: 'warn', title: t('variables.copyFailed'), actions: [] });
    }
  }

  // Opening the screen takes focus into it, like the other sheets; ⎋ in a filled search field
  // clears it first and leaves closing the screen to the next ⎋.
  let search: HTMLInputElement | undefined = $state();
  onMount(() => search?.focus());

  function onSearchKey(event: KeyboardEvent): void {
    if (event.key !== 'Escape' || store.query === '') return;
    event.preventDefault();
    store.query = '';
  }

  const filterLabel = (filter: VariableFilter): string =>
    filter === 'all' ? t('variables.filter.all') : filter === 'missing' ? t('variables.filter.missing') : t('variables.filter.kind', { kind: t(`editor.variable.kind.${filter}`) });
</script>

<div class="variables" role="region" aria-label={t('variables.label')}>
  <div class="header">
    <button type="button" class="back" aria-label={t('variables.back.label')} use:tooltip={t('variables.back.label')} onclick={onBack}>
      <span aria-hidden="true">‹</span>
      {t('variables.back')}
    </button>
    <h2 class="label">{t('variables.label')}</h2>
    <label class="environment">
      <span class="visually-hidden">{t('variables.environment')}</span>
      <select value={environment ?? ''} onchange={(event) => app.workspace.selectEnvironment(event.currentTarget.value || null)}>
        <option value="">{t('variables.noEnvironment')}</option>
        {#each environments as env (env.name)}
          <option value={env.name}>{env.name}</option>
        {/each}
      </select>
    </label>
  </div>
  <div class="toolbar">
    <label class="search">
      <span class="search-label">{t('variables.search')}</span>
      <input type="search" placeholder={t('variables.search.placeholder')} bind:value={store.query} bind:this={search} onkeydown={onSearchKey} spellcheck="false" />
    </label>
    <label>
      <span class="visually-hidden">{t('variables.filter')}</span>
      <select bind:value={store.filter}>
        {#each ['all', 'missing', ...kinds] as VariableFilter[] as filter (filter)}
          <option value={filter}>{filterLabel(filter)}</option>
        {/each}
      </select>
    </label>
    <button type="button" disabled={!hasGlobals} onclick={() => void store.clearGlobals()}>{t('variables.clearGlobals')}</button>
  </div>
  <p class="summary" role="status">{store.loading && store.entries.length === 0 ? t('variables.loading') : summary}</p>
  <div class="list">
    {#if store.error}
      <div class="state" role="alert">
        <h3>{t('variables.error')}</h3>
        <pre class="selectable">{store.error}</pre>
      </div>
    {:else if store.entries.length === 0 && !store.loading}
      <div class="state">
        <h3>{t('variables.empty.title')}</h3>
        <p>{t('variables.empty.hint')}</p>
      </div>
    {:else if rows.length === 0 && !store.loading}
      <div class="state"><p>{t('variables.empty.filtered')}</p></div>
    {:else}
      <table>
        <caption class="visually-hidden">{t('variables.label')}</caption>
        <thead>
          <tr>
            <th scope="col" class="first">{t('variables.column.name')}</th>
            <th scope="col">{t('variables.column.value')}</th>
            <th scope="col">{t('variables.column.source')}</th>
          </tr>
        </thead>
        <tbody>
          {#each rows as entry (entry.name)}
            <VariableRow
              {entry}
              {environment}
              hasFile={active?.loaded === true}
              revealed={store.revealed[entry.name]}
              onReveal={() => void store.reveal(entry.name)}
              onHide={() => store.hide(entry.name)}
              onOpen={(file, line) => void store.openDefinition(file, line)}
              onCopy={(location) => void copy(location)}
              onSave={(value) => store.save(entry.name, value)}
            />
          {/each}
        </tbody>
      </table>
    {/if}
    <p class="precedence">{t('variables.precedence')}</p>
  </div>
</div>

<style>
  .variables {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--content);
  }

  .header {
    flex: 0 0 var(--bar-height);
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding: 0 12px 0 8px;
    border-bottom: 1px solid var(--line);
    background: var(--raised);
  }

  .back {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 4px;
    height: 24px;
    padding: 0 6px;
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    color: var(--ink);
    font-size: var(--text-m);
  }

  .back span {
    font-size: var(--text-l);
  }

  .label {
    margin: 0;
    color: var(--ink);
    font-size: var(--text-l);
    font-weight: 600;
  }

  .environment {
    margin-left: auto;
  }

  select,
  input {
    height: var(--control-height);
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--content);
    color: var(--ink);
    font-size: var(--text-m);
  }

  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    padding: 8px 16px;
  }

  .search {
    flex: 1 1 14em;
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
  }

  .search-label {
    flex: 0 0 auto;
    color: var(--text);
    font-size: var(--text-s);
  }

  .search input {
    flex: 1;
    min-width: 0;
    padding: 0 6px;
  }

  .toolbar button {
    height: var(--control-height);
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
    font-size: var(--text-m);
    white-space: nowrap;
  }

  .toolbar button:disabled {
    color: var(--muted);
  }

  .summary {
    margin: 0;
    padding: 0 16px 8px;
    border-bottom: 1px solid var(--line);
    color: var(--text);
    font-family: var(--font-code);
    font-size: var(--text-s);
  }

  .list {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }

  table {
    width: 100%;
    border-collapse: collapse;
  }

  thead th {
    position: sticky;
    top: 0;
    padding: 6px 8px;
    border-bottom: 1px solid var(--line);
    background: var(--raised);
    color: var(--muted);
    font-size: var(--text-s);
    font-weight: 600;
    text-align: left;
  }

  thead th.first {
    padding-left: 16px;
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

  .precedence {
    margin: 0;
    padding: 12px 16px;
    color: var(--muted);
    font-size: var(--text-s);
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
