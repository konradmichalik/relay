<script lang="ts">
  // Concept §7.4 "Enrich": the response compared with the spec, advisory only. Deviations list
  // their path; "Insert as client.test" writes a portable check into the response handler.
  import { t } from '../i18n';
  import type { SchemaResult } from '../ipc/contract';

  let {
    schema,
    status,
    onInsertCheck,
    onReveal,
  }: {
    schema: SchemaResult | null;
    status: number | null;
    onInsertCheck?: () => void;
    /** Shows the field of a deviation's JSON pointer in the body. */
    onReveal?: (pointer: string) => void;
  } = $props();

  const id = $props.id();
  let open = $state(false);
  $effect(() => {
    void schema;
    open = false;
  });

  const shown = $derived(
    schema !== null && ['matches', 'noSchema', 'deviates', 'undocumentedStatus', 'skipped'].includes(schema.status),
  );
  const warn = $derived(schema?.status === 'deviates' || schema?.status === 'undocumentedStatus');
  const count = $derived(schema ? schema.deviations.length + schema.moreDeviations : 0);
  const summary = $derived.by(() => {
    if (!schema) return '';
    switch (schema.status) {
      case 'deviates':
        return count === 1 ? t('response.schema.deviationsOne') : t('response.schema.deviations', { count: String(count) });
      case 'undocumentedStatus':
        return t('response.schema.undocumented', { status: String(status ?? '') });
      case 'skipped':
        return t('response.schema.skipped');
      default:
        return schema.schemaName
          ? t('response.schema.matches', { response: schema.response ?? '', schema: schema.schemaName })
          : t('response.schema.matchesPlain', { response: schema.response ?? '' });
    }
  });
  const operation = $derived(schema?.matchedOperation ? `${schema.matchedOperation.method} ${schema.matchedOperation.path}` : null);
  const details = $derived(schema !== null && (schema.deviations.length > 0 || schema.note !== null));
  const canInsert = $derived(
    onInsertCheck !== undefined && schema !== null && schema.response !== null && ['matches', 'noSchema', 'deviates'].includes(schema.status),
  );
</script>

{#if schema && shown}
  <section class="schema" class:warn aria-label={t('response.schema.label')}>
    <div class="bar">
      {#if details}
        <button type="button" class="summary rl-in" aria-expanded={open} aria-controls="{id}-list" onclick={() => (open = !open)}>
          <span class="mark" aria-hidden="true">{warn ? '⚠' : '✓'}</span>
          <span class="text">{summary}</span>
          {#if operation}<span class="operation">· {operation}</span>{/if}
          <svg class="chevron" class:open width="11" height="11" viewBox="0 0 24 24" aria-hidden="true"><path d="M6 9l6 6 6-6" /></svg>
        </button>
      {:else}
        <p class="summary rl-in">
          <span class="mark" class:muted={schema.status === 'skipped'} aria-hidden="true">{schema.status === 'skipped' ? '–' : '✓'}</span>
          <span class="text">{summary}</span>
          {#if operation}<span class="operation">· {operation}</span>{/if}
        </p>
      {/if}
      {#if canInsert}
        <button type="button" class="insert" title={t('response.schema.insert.label')} onclick={() => onInsertCheck?.()}>
          {t('response.schema.insert')}
        </button>
      {/if}
    </div>
    {#if open && details}
      <ul id="{id}-list" class="list">
        {#each schema.deviations as deviation (deviation.pointer + deviation.keyword)}
          {@const detail = deviation.message.slice(deviation.path.length + 2)}
          {#if onReveal}
            <li>
              <button
                type="button"
                class="jump"
                aria-label="{t('response.schema.reveal', { path: deviation.path })}: {detail}"
                title={t('response.schema.reveal', { path: deviation.path })}
                onclick={() => onReveal(deviation.pointer)}><code>{deviation.path}</code> {detail}</button
              >
            </li>
          {:else}
            <li class="selectable"><code>{deviation.path}</code> {detail}</li>
          {/if}
        {/each}
        {#if schema.moreDeviations > 0}
          <li class="more">{t('response.schema.more', { count: String(schema.moreDeviations) })}</li>
        {/if}
        {#if schema.note}
          <li class="more selectable">{schema.note}</li>
        {/if}
      </ul>
    {/if}
  </section>
{/if}

<style>
  .schema {
    flex: 0 0 auto;
    border-top: 1px solid var(--line);
  }

  .schema.warn .bar {
    background: color-mix(in srgb, var(--warn) 6%, var(--content));
  }

  .bar {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-right: 12px;
  }

  .summary {
    flex: 1 1 auto;
    min-width: 0;
    height: var(--bar-height);
    display: flex;
    align-items: center;
    gap: 8px;
    margin: 0;
    padding: 0 16px;
    border: 0;
    background: transparent;
    text-align: left;
    font-size: var(--text-m);
    color: var(--ink);
  }

  .mark {
    flex: 0 0 auto;
    width: 13px;
    font-weight: 600;
    color: var(--ok-text);
  }

  .warn .mark {
    color: var(--warn-text);
  }

  .mark.muted {
    color: var(--muted);
  }

  .warn .text {
    color: var(--warn-text);
    font-weight: 600;
  }

  .operation {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-family: var(--font-code);
    font-size: var(--text-s);
    color: var(--muted);
  }

  .chevron {
    flex: 0 0 auto;
    margin-left: auto;
    fill: none;
    stroke: var(--muted);
    stroke-width: 2;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .chevron.open {
    transform: rotate(180deg);
  }

  .insert {
    flex: 0 0 auto;
    min-height: 24px;
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
    font-size: var(--text-s);
    font-weight: 500;
    white-space: nowrap;
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-height: 30vh;
    margin: 0;
    padding: 4px 16px 12px 37px;
    overflow: auto;
    list-style: none;
    font-family: var(--font-code);
    font-size: var(--text-s);
    color: var(--text);
  }

  .list code {
    font-weight: 600;
    color: var(--ink);
  }

  .jump {
    display: block;
    width: calc(100% + 8px);
    margin: 0 -4px;
    padding: 0 4px;
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    text-align: left;
    font: inherit;
    color: inherit;
  }

  .jump:hover {
    background: var(--selection);
  }

  .jump code {
    text-decoration: underline wavy var(--warn-text);
    text-underline-offset: 3px;
  }

  .list .more {
    color: var(--muted);
  }
</style>
