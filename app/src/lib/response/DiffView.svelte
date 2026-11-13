<script lang="ts">
  import { tick, untrack } from 'svelte';
  import { locale, t } from '../i18n';
  import type { MessageKey } from '../i18n';
  import type { DiffChange, ResponseDiff } from '../ipc/contract';
  import { errorMessage } from '../state/errors';
  import { type DiffSource, diffSummary, formatSizes, formatValue, isDiffKey, shownHeaders } from './diff';
  import { formatSize } from './format';
  import { tooltip } from '../ui/tooltip';

  let { source, onReveal }: { source: DiffSource; onReveal?: (pointer: string) => void } = $props();

  // Text and glyph carry the change; colour only repeats it.
  const CHANGE: Record<DiffChange, { glyph: string; word: MessageKey }> = {
    added: { glyph: '+', word: 'response.diff.added' },
    removed: { glyph: '−', word: 'response.diff.removed' },
    changed: { glyph: '~', word: 'response.diff.changed' },
  };
  const LINE_GLYPH = { same: ' ', added: '+', removed: '−' } as const;

  const id = $props.id();
  // The base defaults to the response before the current one; ‹ › and { } move it.
  let chosenBase = $state(untrack(() => source.current - 1));
  const basePosition = $derived(Math.min(Math.max(chosenBase, 1), source.current - 1));
  const total = $derived(source.history.entries.length);
  const currentId = $derived(source.history.entries[source.current - 1]?.id ?? null);
  const baseEntry = $derived(source.history.entries[basePosition - 1] ?? null);
  const baseId = $derived(baseEntry?.id ?? null);
  const baseTime = $derived(
    baseEntry ? new Intl.DateTimeFormat(locale, { dateStyle: 'medium', timeStyle: 'short' }).format(baseEntry.timestampMs) : '',
  );

  let showVolatile = $state(false);
  let result = $state.raw<{ diff: ResponseDiff } | { error: string } | null>(null);
  const diff = $derived(result && 'diff' in result ? result.diff : null);

  $effect(() => {
    const current = currentId;
    const base = baseId;
    result = null;
    if (current === null || base === null) return;
    let live = true;
    untrack(() => source.load(current, base)).then(
      (loaded) => {
        if (live) result = { diff: loaded };
      },
      (error: unknown) => {
        if (live) result = { error: errorMessage(error) };
      },
    );
    return () => {
      live = false;
    };
  });

  const headers = $derived(diff ? shownHeaders(diff.headers, showVolatile) : []);
  const volatileCount = $derived(diff ? diff.headers.filter((header) => header.volatile).length : 0);
  const summary = $derived(
    diff ? diffSummary(diff, showVolatile) : result && 'error' in result ? t('response.diff.failed', { message: result.error }) : t('response.diff.loading'),
  );
  const statusText = (status: number | null): string => (status === null ? t('response.diff.noResponse') : String(status));

  let older: HTMLButtonElement | undefined = $state();
  let newer: HTMLButtonElement | undefined = $state();

  /** Moves the base; focus on a button that just became disabled goes to the other one. */
  function step(by: -1 | 1): void {
    const next = basePosition + by;
    if (next < 1 || next > source.current - 1) return;
    chosenBase = next;
    void tick().then(() => {
      const focused = document.activeElement;
      if (focused instanceof HTMLButtonElement && focused.disabled) (focused === older ? newer : older)?.focus();
    });
  }

  function onKey(event: KeyboardEvent): void {
    const direction = isDiffKey(event);
    if (direction === null) return;
    event.preventDefault();
    step(direction === 'older' ? -1 : 1);
  }
</script>

<svelte:window onkeydown={onKey} />

<div class="diff" role="region" aria-label={t('response.diff.label')}>
  <div class="bar">
    <div class="base" role="group" aria-label={t('response.diff.baseGroup')}>
      <button
        type="button"
        class="step"
        bind:this={older}
        aria-label={t('response.diff.older')}
        use:tooltip={t('response.diff.older')}
        disabled={basePosition <= 1}
        onclick={() => step(-1)}>‹</button
      >
      <span class="label">{t('response.diff.base', { n: String(basePosition), m: String(total), time: baseTime })}</span>
      <button
        type="button"
        class="step"
        bind:this={newer}
        aria-label={t('response.diff.newer')}
        use:tooltip={t('response.diff.newer')}
        disabled={basePosition >= source.current - 1}
        onclick={() => step(1)}>›</button
      >
    </div>
    <label class="toggle" use:tooltip={t('response.diff.volatileHint')}>
      <input type="checkbox" bind:checked={showVolatile} />
      {t('response.diff.volatile', { count: String(volatileCount) })}
    </label>
  </div>

  <p class="summary" aria-live="polite" aria-atomic="true">{summary}</p>

  {#if diff}
    {#if diff.partial}
      <p class="notice">{t('response.diff.partial')}</p>
    {/if}

    <section aria-labelledby="{id}-status">
      <h3 id="{id}-status">{t('response.diff.section.status')}</h3>
      {#if diff.status.before === diff.status.after}
        <p class="line">{t('response.diff.statusUnchanged', { status: statusText(diff.status.after) })}</p>
      {:else}
        <p class="line" data-change="changed">
          <span class="glyph" aria-hidden="true">~</span>
          <span class="visually-hidden">{t('response.diff.changed')}:</span>
          <code>{statusText(diff.status.before)}</code> → <code>{statusText(diff.status.after)}</code>
        </p>
      {/if}
    </section>

    <section aria-labelledby="{id}-headers">
      <h3 id="{id}-headers">{t('response.diff.section.headers')}</h3>
      {#if headers.length > 0}
        <table class="changes selectable">
          <thead>
            <tr>
              <th scope="col"><span class="visually-hidden">{t('response.diff.column.change')}</span></th>
              <th scope="col">{t('response.diff.column.name')}</th>
              <th scope="col">{t('response.diff.column.before')}</th>
              <th scope="col">{t('response.diff.column.after')}</th>
            </tr>
          </thead>
          <tbody>
            {#each headers as header, index (index)}
              <tr data-change={header.change}>
                <td class="glyph"><span aria-hidden="true">{CHANGE[header.change].glyph}</span><span class="visually-hidden">{t(CHANGE[header.change].word)}</span></td>
                <th scope="row">{header.name}</th>
                <td class="before">{header.before ?? ''}</td>
                <td class="after">{header.after ?? ''}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      {:else}
        <p class="line muted">{t('response.diff.noHeaders')}</p>
      {/if}
      {#if !showVolatile && volatileCount > 0}
        <p class="line muted">
          {t(volatileCount === 1 ? 'response.diff.hiddenHeadersOne' : 'response.diff.hiddenHeaders', { count: String(volatileCount) })}
        </p>
      {/if}
    </section>

    <section aria-labelledby="{id}-body">
      <h3 id="{id}-body">{t('response.diff.section.body')}</h3>
      {#if diff.body.kind === 'equal'}
        <p class="line muted">{t('response.diff.equal', { size: formatSize(diff.body.size) })}</p>
      {:else if diff.body.kind === 'opaque'}
        <p class="line">
          {t(diff.body.reason === 'binary' ? 'response.diff.binary' : 'response.diff.tooLarge', {
            sizes: formatSizes(diff.body.beforeSize, diff.body.afterSize),
          })}
        </p>
      {:else if diff.body.kind === 'json'}
        {#if diff.body.arrays.length > 0}
          <ul class="arrays">
            {#each diff.body.arrays as array (array.pointer)}
              <li>
                {t('response.diff.array', {
                  pointer: array.pointer || t('response.diff.root'),
                  before: String(array.before),
                  after: String(array.after),
                })}
              </li>
            {/each}
          </ul>
        {/if}
        <table class="changes selectable">
          <thead>
            <tr>
              <th scope="col"><span class="visually-hidden">{t('response.diff.column.change')}</span></th>
              <th scope="col">{t('response.diff.column.field')}</th>
              <th scope="col">{t('response.diff.column.before')}</th>
              <th scope="col">{t('response.diff.column.after')}</th>
            </tr>
          </thead>
          <tbody>
            {#each diff.body.changes as change (change.pointer)}
              {@const label = change.pointer || t('response.diff.root')}
              <tr data-change={change.change}>
                <td class="glyph"><span aria-hidden="true">{CHANGE[change.change].glyph}</span><span class="visually-hidden">{t(CHANGE[change.change].word)}</span></td>
                <th scope="row">
                  {#if onReveal && change.change !== 'removed' && !diff.partial}
                    <button type="button" class="pointer" use:tooltip={t('response.diff.reveal', { pointer: label })} aria-label={t('response.diff.reveal', { pointer: label })} onclick={() => onReveal(change.pointer)}
                      >{label}</button
                    >
                  {:else}
                    <code>{label}</code>
                  {/if}
                </th>
                <td class="before"><code>{'before' in change ? formatValue(change.before) : ''}</code></td>
                <td class="after"><code>{'after' in change ? formatValue(change.after) : ''}</code></td>
              </tr>
            {/each}
          </tbody>
        </table>
        {#if diff.body.omitted > 0}
          <p class="line muted">{t('response.diff.omitted', { count: String(diff.body.omitted) })}</p>
        {/if}
      {:else}
        {#each diff.body.hunks as hunk, index (index)}
          <p class="hunk">{t('response.diff.hunk', { before: String(hunk.beforeStart), after: String(hunk.afterStart) })}</p>
          <pre class="lines selectable">{#each hunk.lines as line, n (n)}<span class="text-line" data-op={line.op}
                ><span aria-hidden="true">{LINE_GLYPH[line.op]} </span>{#if line.op !== 'same'}<span class="visually-hidden"
                    >{t(CHANGE[line.op].word)}: </span
                  >{/if}{line.text}
</span>{/each}</pre>
        {/each}
        {#if diff.body.omitted > 0}
          <p class="line muted">{t('response.diff.omittedLines', { count: String(diff.body.omitted) })}</p>
        {/if}
      {/if}
    </section>
  {/if}
</div>

<style>
  .diff {
    display: flex;
    flex-direction: column;
    padding-bottom: 12px;
  }

  .bar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 12px;
    padding: 6px 16px;
    border-bottom: 1px solid var(--line);
    background: var(--raised);
    font-size: var(--text-s);
    color: var(--muted);
  }

  .base {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
  }

  .step {
    width: 24px;
    height: 24px;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--content);
    color: var(--ink);
    font-size: var(--text-l);
    line-height: 1;
  }

  .step:disabled {
    color: var(--muted);
    opacity: 0.5;
  }

  .toggle {
    display: flex;
    align-items: center;
    gap: 6px;
    margin-left: auto;
  }

  .summary {
    margin: 0;
    padding: 8px 16px;
    border-bottom: 1px solid var(--line);
    font-size: var(--text-m);
    font-weight: 500;
    color: var(--ink);
  }

  .notice {
    margin: 0;
    padding: 6px 16px;
    border-bottom: 1px solid var(--line);
    background: var(--raised);
    font-size: var(--text-s);
    color: var(--warn-text);
  }

  h3 {
    margin: 12px 16px 4px;
    font-size: var(--text-s);
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.04em;
    color: var(--muted);
  }

  .line {
    margin: 0;
    padding: 2px 16px;
    font-size: var(--text-m);
    color: var(--text);
  }

  .muted {
    color: var(--muted);
  }

  .changes {
    width: calc(100% - 32px);
    margin: 0 16px;
    border-collapse: collapse;
    table-layout: fixed;
    font-family: var(--font-code);
    font-size: var(--text-code);
    line-height: 20px;
  }

  .changes thead th {
    font-family: var(--font-ui);
    font-size: var(--text-s);
    font-weight: 500;
    color: var(--muted);
    text-align: left;
  }

  .changes th,
  .changes td {
    padding: 2px 8px 2px 0;
    vertical-align: top;
    text-align: left;
    overflow-wrap: anywhere;
  }

  .changes tbody th {
    font-weight: 400;
    color: var(--ink);
  }

  .changes tbody tr + tr {
    border-top: 1px solid var(--line);
  }

  .changes th:first-child,
  .changes td.glyph {
    width: 20px;
  }

  .glyph {
    font-family: var(--font-code);
    font-weight: 600;
  }

  [data-change='added'] .glyph,
  [data-op='added'] {
    color: var(--ok-text);
  }

  [data-change='removed'] .glyph,
  [data-op='removed'] {
    color: var(--risk-text);
  }

  [data-change='changed'] .glyph,
  [data-change='changed'].line .glyph {
    color: var(--warn-text);
  }

  .before code,
  td.before {
    color: var(--text);
  }

  .after code,
  td.after {
    color: var(--ink);
  }

  .pointer {
    min-height: 24px;
    padding: 0;
    border: 0;
    background: transparent;
    font-family: var(--font-code);
    font-size: var(--text-code);
    color: var(--action);
    text-align: left;
    text-decoration: underline;
    text-underline-offset: 2px;
    overflow-wrap: anywhere;
  }

  .arrays {
    margin: 0 16px 6px;
    padding-left: 16px;
    font-size: var(--text-m);
    color: var(--text);
  }

  .hunk {
    margin: 8px 16px 0;
    font-size: var(--text-s);
    color: var(--muted);
  }

  .lines {
    margin: 2px 16px 0;
    padding: 4px 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    font-family: var(--font-code);
    font-size: var(--text-code);
    line-height: 20px;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    color: var(--text);
  }

  .text-line {
    display: block;
    padding: 0 8px;
  }

  [data-op='added'] {
    background: color-mix(in srgb, var(--ok) 10%, transparent);
  }

  [data-op='removed'] {
    background: color-mix(in srgb, var(--risk) 10%, transparent);
  }

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  @media (forced-colors: active) {
    .step:disabled {
      color: GrayText;
    }
  }
</style>
