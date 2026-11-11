<script lang="ts">
  import { locale, t } from '../i18n';
  import ChecksLine from './ChecksLine.svelte';
  import { headerValue } from './contentType';
  import { formatDuration, formatSize } from './format';
  import ResponseBody from './ResponseBody.svelte';
  import type { Shown } from './shown';
  import StateNote from './StateNote.svelte';
  import { errorLook, hostOf, statusLine, statusTone } from './status';
  import StatusRow from './StatusRow.svelte';
  import Timing from './Timing.svelte';

  let { shown, onLatest }: { shown: Shown; onLatest: () => void } = $props();

  const id = $props.id();
  let timingOpen = $state(false);
  const look = $derived(shown.error ? errorLook(shown.error.kind) : null);
  const scriptFailed = $derived(look?.scope === 'script');
  const location = $derived(
    shown.status !== null && shown.status >= 300 && shown.status < 400 ? headerValue(shown.headers, 'location') : null,
  );
  const label = $derived(
    shown.status !== null ? statusLine(shown.status) : look ? t(look.title) : t('response.cancelled'),
  );
  const tone = $derived(shown.status !== null ? statusTone(shown.status) : look ? 'risk' : 'neutral');
  const when = $derived(
    shown.past
      ? new Intl.DateTimeFormat(locale, { dateStyle: 'medium', timeStyle: 'medium' }).format(shown.past.timestampMs)
      : null,
  );
</script>

<StatusRow {tone} {label} words={shown.status === null}>
  {#snippet extra()}
    {#if scriptFailed && shown.status !== null}
      <span class="aborted">{t('response.error.handlerAborted')}</span>
    {/if}
  {/snippet}
  {#if shown.durationMs !== null}
    {#if shown.timings}
      <button
        type="button"
        class="duration"
        class:open={timingOpen}
        aria-expanded={timingOpen}
        aria-controls="{id}-timing"
        title={t('response.timing.toggle')}
        onclick={() => (timingOpen = !timingOpen)}>{formatDuration(shown.durationMs)}</button
      >
    {:else}
      <span class="value">{formatDuration(shown.durationMs)}</span>
    {/if}
  {/if}
  {#if shown.sizeBytes !== null}
    <span class="value">{formatSize(shown.sizeBytes)}</span>
  {/if}
</StatusRow>

{#if timingOpen && shown.timings}
  <Timing timings={shown.timings} id="{id}-timing" />
{/if}

{#if shown.past}
  <div class="past">
    <span>
      {t('response.history.past', { time: when ?? '' })}{#if shown.past.environment}
        · {shown.past.environment}{/if}
    </span>
    <button type="button" onclick={onLatest}>{t('response.history.latest')}</button>
  </div>
{/if}

{#if shown.error && look && shown.status === null}
  <StateNote detail={shown.error.message}>
    {look.hint ? t(look.hint, { host: hostOf(shown.url) }) : t('response.error.noResponse')}
  </StateNote>
{:else if shown.error && scriptFailed}
  <StateNote detail={shown.error.message}>{t('response.error.script.hint')}</StateNote>
{:else if shown.status === null}
  <StateNote>{t('response.cancelled.hint')}</StateNote>
{/if}

{#if location}
  <p class="redirect">{t('response.redirect', { location })}</p>
{/if}

{#if shown.status !== null}
  <ResponseBody status={shown.status} headers={shown.headers} bodyUrl={shown.bodyUrl} bodyTruncated={shown.bodyTruncated} />
{:else}
  <div class="spacer"></div>
{/if}

<ChecksLine checks={shown.checks} globalsSet={shown.globalsSet} />

<style>
  .aborted {
    margin-left: -8px;
    font-family: var(--font-ui);
    font-weight: 600;
    color: var(--risk-text);
  }

  .value {
    color: var(--text);
  }

  .duration {
    height: 24px;
    margin: 0 -6px;
    padding: 0 6px;
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    font-family: var(--font-code);
    font-size: var(--text-m);
    color: var(--text);
    text-decoration: underline dotted var(--muted);
    text-underline-offset: 3px;
  }

  .duration.open {
    background: var(--line);
    text-decoration: none;
  }

  .past {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 6px 16px;
    border-bottom: 1px solid var(--line);
    background: var(--raised);
    font-size: var(--text-s);
    color: var(--muted);
  }

  .past button {
    margin-left: auto;
    height: 24px;
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
    font-size: var(--text-m);
    font-weight: 500;
  }

  .redirect {
    margin: 0;
    padding: 6px 16px;
    border-bottom: 1px solid var(--line);
    font-family: var(--font-code);
    font-size: var(--text-s);
    color: var(--warn-text);
    overflow-wrap: anywhere;
  }

  .spacer {
    flex: 1;
  }
</style>
