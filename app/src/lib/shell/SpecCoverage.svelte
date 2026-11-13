<script lang="ts">
  // Concept §7.4 "Generate": how many spec operations the saved files reach. The count opens the
  // operations without a request; choosing one appends a request for it to the active file.
  import { t } from '../i18n';
  import type { SpecCoverage, SpecEndpoint } from '../ipc/contract';
  import { methodColor } from '../response/status';

  let { coverage, onCreate }: { coverage: SpecCoverage | null; onCreate: (endpoint: SpecEndpoint) => void } = $props();

  const id = $props.id();
  let open = $state(false);
  let toggle = $state<HTMLButtonElement | null>(null);
  const label = $derived(coverage ? t('spec.coverage.count', { covered: String(coverage.covered), total: String(coverage.total) }) : '');

  function onKey(event: KeyboardEvent): void {
    if (event.key !== 'Escape') return;
    event.preventDefault();
    event.stopPropagation();
    open = false;
    toggle?.focus();
  }
</script>

{#if coverage && coverage.total > 0}
  <div class="coverage">
    {#if coverage.uncovered.length > 0}
      <button
        type="button"
        class="count"
        bind:this={toggle}
        aria-expanded={open}
        aria-controls="{id}-list"
        title={t('spec.coverage.hint')}
        onclick={() => (open = !open)}
      >
        <span>{label}</span>
        <svg class="chevron" class:open width="11" height="11" viewBox="0 0 24 24" aria-hidden="true"><path d="M6 15l6-6 6 6" /></svg>
      </button>
      {#if open}
        <!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
        <ul id="{id}-list" class="list" aria-label={t('spec.coverage.listLabel')} onkeydown={onKey}>
          {#each coverage.uncovered as endpoint (`${endpoint.specId} ${endpoint.method} ${endpoint.path}`)}
            <li>
              <button
                type="button"
                title={t('spec.coverage.create', { endpoint: `${endpoint.method} ${endpoint.path}` })}
                aria-label={[t('spec.coverage.create', { endpoint: `${endpoint.method} ${endpoint.path}` }), endpoint.summary].filter(Boolean).join(', ')}
                onclick={() => onCreate(endpoint)}
              >
                <span class="method" data-method={methodColor(endpoint.method)}>{endpoint.method}</span>
                <span class="path">{endpoint.path}</span>
                {#if endpoint.summary}<span class="summary">{endpoint.summary}</span>{/if}
              </button>
            </li>
          {/each}
        </ul>
      {/if}
    {:else}
      <p class="count">{label}</p>
    {/if}
  </div>
{/if}

<style>
  .coverage {
    flex: 0 0 auto;
    display: flex;
    flex-direction: column-reverse;
    border-top: 1px solid var(--line);
  }

  .count {
    display: flex;
    align-items: center;
    gap: 6px;
    width: 100%;
    min-height: var(--row-height);
    margin: 0;
    padding: 0 16px;
    border: 0;
    background: transparent;
    text-align: left;
    font-size: var(--text-s);
    color: var(--muted);
  }

  button.count:hover {
    color: var(--ink);
  }

  .chevron {
    flex: 0 0 auto;
    margin-left: auto;
    fill: none;
    stroke: currentColor;
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .chevron.open {
    transform: rotate(180deg);
  }

  .list {
    max-height: 30vh;
    margin: 0;
    padding: 4px 8px;
    overflow: auto;
    list-style: none;
    border-bottom: 1px solid var(--line);
  }

  .list button {
    display: flex;
    align-items: baseline;
    gap: 6px;
    width: 100%;
    min-height: var(--row-height);
    padding: 2px 8px;
    border: 0;
    border-radius: var(--radius-m);
    background: transparent;
    text-align: left;
    font-size: var(--text-m);
    color: var(--text);
  }

  .list button:hover {
    background: var(--selection);
  }

  .method {
    flex: 0 0 auto;
    font-family: var(--font-code);
    font-size: var(--text-s);
    font-weight: 600;
  }

  .path {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--font-code);
    font-size: var(--text-s);
    color: var(--ink);
  }

  .summary {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-s);
    color: var(--muted);
  }
</style>
