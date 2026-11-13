<script lang="ts">
  // The foot of the response card (Signal boards): the globals a handler set, and when the response
  // came. The time is kept current while the card is shown.
  import { onMount } from 'svelte';
  import { locale, t } from '../i18n';

  let { globals, at }: { globals: string[]; at: number | null } = $props();

  let now = $state(Date.now());
  onMount(() => {
    const timer = setInterval(() => (now = Date.now()), 30_000);
    return () => clearInterval(timer);
  });

  const when = $derived.by(() => {
    if (at === null) return null;
    const seconds = Math.max(0, Math.round((now - at) / 1000));
    if (seconds < 45) return t('response.footer.justNow');
    const format = new Intl.RelativeTimeFormat(locale, { numeric: 'auto' });
    if (seconds < 3600) return format.format(-Math.round(seconds / 60), 'minute');
    if (seconds < 86_400) return format.format(-Math.round(seconds / 3600), 'hour');
    return format.format(-Math.round(seconds / 86_400), 'day');
  });
</script>

{#if globals.length > 0 || when}
  <div class="footer">
    {#if globals.length > 0}
      <span class="set">{t('response.footer.set')}</span>
      {#each globals as name (name)}
        <code class="chip">{t('response.footer.global', { name })}</code>
      {/each}
    {/if}
    {#if when}<span class="when">{when}</span>{/if}
  </div>
{/if}

<style>
  .footer {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 6px;
    min-height: var(--bar-height);
    padding: 0 16px;
    border-top: 1px solid var(--line);
    color: var(--muted);
    font-size: var(--text-m);
  }

  .chip {
    padding: 1px 6px;
    border-radius: var(--radius-s);
    background: color-mix(in srgb, var(--action) 10%, transparent);
    color: var(--variable);
    font-family: var(--font-code);
    font-size: var(--text-s);
  }

  .when {
    margin-left: auto;
  }
</style>
