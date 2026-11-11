<script lang="ts">
  import { t } from '../i18n';
  import { methodTier } from './status';

  let {
    method,
    url,
    position,
    total,
    onPrevious,
    onNext,
  }: {
    method: string | null;
    url: string | null;
    /** `n` of `n / m`, `null` hides the counter. */
    position: number | null;
    total: number;
    onPrevious: (() => void) | null;
    onNext: (() => void) | null;
  } = $props();

  // The host is dimmed so the path, which differs between requests, stands out (MainV2 board).
  const parts = $derived.by(() => {
    const match = url?.match(/^([a-z][a-z0-9+.-]*:\/\/[^/?#]*)(.*)$/i);
    return match ? { origin: match[1], rest: match[2] } : { origin: '', rest: url ?? '' };
  });
</script>

<div class="header">
  {#if method}
    <span class="method {methodTier(method)}">{method.toUpperCase()}</span>
  {/if}
  <span class="url selectable" title={url ?? undefined}><span class="origin">{parts.origin}</span>{parts.rest}</span>
  {#if position !== null}
    <div class="history" role="group" aria-label={t('response.history.label')}>
      <button type="button" aria-label={t('response.history.previous')} disabled={!onPrevious} onclick={() => onPrevious?.()}>‹</button>
      <span>{t('response.history.position', { n: String(position), m: String(total) })}</span>
      <button type="button" aria-label={t('response.history.next')} disabled={!onNext} onclick={() => onNext?.()}>›</button>
    </div>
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

  .method {
    flex: 0 0 auto;
    padding: 1px 5px;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    font-size: var(--text-s);
    font-weight: 600;
    color: var(--ink);
  }

  .method.write {
    border-color: transparent;
    background: var(--line);
  }

  .method.destroy {
    border-color: transparent;
    background: color-mix(in srgb, var(--risk) 14%, transparent);
    color: var(--risk-text);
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
