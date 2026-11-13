<script lang="ts">
  import { t } from '../i18n';
  import LastRunButton from '../runner/LastRunButton.svelte';
  import type { LastRunLink } from '../views';
  import { methodColor } from './status';
  import { tooltip } from '../ui/tooltip';

  let {
    method,
    url,
    position,
    total,
    onPrevious,
    onNext,
    lastRun = null,
  }: {
    method: string | null;
    url: string | null;
    /** `n` of `n / m`, `null` hides the counter. */
    position: number | null;
    total: number;
    onPrevious: (() => void) | null;
    onNext: (() => void) | null;
    lastRun?: LastRunLink | null;
  } = $props();

  // The host is dimmed so the path, which differs between requests, stands out (MainV2 board).
  const parts = $derived.by(() => {
    const match = url?.match(/^([a-z][a-z0-9+.-]*:\/\/[^/?#]*)(.*)$/i);
    return match ? { origin: match[1], rest: match[2] } : { origin: '', rest: url ?? '' };
  });
</script>

<div class="header">
  {#if method}
    <span class="method" data-method={methodColor(method)}>{method.toUpperCase()}</span>
  {/if}
  <span class="url selectable" use:tooltip={url ?? undefined}><span class="origin">{parts.origin}</span>{parts.rest}</span>
  {#if position !== null}
    <div class="history" role="group" aria-label={t('response.history.label')}>
      <button type="button" aria-label={t('response.history.previous')} disabled={!onPrevious} onclick={() => onPrevious?.()}>‹</button>
      <span>{t('response.history.position', { n: String(position), m: String(total) })}</span>
      <button type="button" aria-label={t('response.history.next')} disabled={!onNext} onclick={() => onNext?.()}>›</button>
    </div>
  {/if}
  {#if lastRun}
    <LastRunButton link={lastRun} />
  {/if}
</div>

<style>
  .header {
    flex: 0 0 var(--bar-height);
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 8px 0 16px;
    border-bottom: 1px solid var(--line);
    background: var(--raised);
    font-family: var(--font-code);
    min-width: 0;
  }

  /* The colour comes from `data-method` (base.css); the tint follows it. */
  .method {
    flex: 0 0 auto;
    padding: 1px 5px;
    border-radius: var(--radius-s);
    background: color-mix(in srgb, currentColor 10%, transparent);
    font-size: var(--text-s);
    font-weight: 600;
  }

  .url {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    font-size: var(--text-m);
    color: var(--ink);
  }

  .origin {
    color: var(--muted);
  }

  .history {
    display: flex;
    align-items: center;
    gap: 2px;
    font-size: var(--text-s);
    color: var(--muted);
  }

  .history button {
    width: 24px;
    height: 24px;
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    color: var(--text);
    font-size: var(--text-l);
  }

  .history button:disabled {
    color: var(--line);
  }
</style>
