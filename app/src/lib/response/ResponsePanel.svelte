<script lang="ts">
  import { t } from '../i18n';
  import EmptyState from '../shell/EmptyState.svelte';
  import type { ResponsePanelProps } from '../views';
  import { formatDuration } from './format';
  import ResponseHeader from './ResponseHeader.svelte';
  import ResponseView from './ResponseView.svelte';
  import { displayedPosition, isTypingTarget, nextPosition, previousPosition, shownResponse } from './shown';
  import StateNote from './StateNote.svelte';
  import StatusRow from './StatusRow.svelte';

  let { state: current, history, position, onNavigate, onCancel, historyBodyUrl }: ResponsePanelProps = $props();

  const total = $derived(history?.entries.length ?? 0);
  const hasLive = $derived(current.kind === 'done');
  const shown = $derived(shownResponse(current, history, position, historyBodyUrl));
  const previous = $derived(previousPosition(position, total, hasLive));
  const next = $derived(nextPosition(position, total, hasLive));
  const browsing = $derived(position !== null && shown !== null);
  const method = $derived(shown?.method ?? (current.kind === 'sending' ? current.method : null));
  const url = $derived(shown?.url ?? (current.kind === 'sending' ? current.url : null));

  let now = $state(Date.now());
  $effect(() => {
    if (current.kind !== 'sending') {
      return;
    }
    now = Date.now();
    const timer = setInterval(() => (now = Date.now()), 100);
    return () => clearInterval(timer);
  });

  /** `[` older, `]` newer; returns whether the key was used. Exported so the shell can forward keys. */
  export function handleKey(event: KeyboardEvent): boolean {
    if (event.metaKey || event.ctrlKey || event.altKey || event.defaultPrevented || isTypingTarget(event.target)) {
      return false;
    }
    if (event.key === '[' && previous !== undefined) {
      onNavigate(previous);
      return true;
    }
    if (event.key === ']' && next !== undefined) {
      onNavigate(next);
      return true;
    }
    return false;
  }
</script>

<svelte:window
  onkeydown={(event) => {
    if (handleKey(event)) {
      event.preventDefault();
    }
  }}
/>

<div class="panel">
  <ResponseHeader
    {method}
    {url}
    position={browsing ? position : displayedPosition(null, total, hasLive)}
    {total}
    onPrevious={previous === undefined ? null : () => onNavigate(previous)}
    onNext={next === undefined ? null : () => onNavigate(next)}
  />

  {#if shown && (browsing || current.kind === 'done')}
    {#key `${position}:${shown.url}:${shown.bodyUrl}`}
      <ResponseView {shown} onLatest={() => onNavigate(null)} />
    {/key}
  {:else if current.kind === 'sending'}
    <StatusRow tone={null} label={t('response.sending')} busy>
      <span>{formatDuration(Math.max(0, now - current.startedAt))}</span>
    </StatusRow>
    <StateNote actions={[{ label: t('response.cancel'), run: onCancel }]}>{t('response.sending.hint')}</StateNote>
  {:else if current.kind === 'refused'}
    <StatusRow tone="risk" label={t('response.error.notSent')} words />
    <StateNote detail={current.error.message}>
      {#if current.error.missingVariables?.length}
        {t('response.refused.missing')}
        {#each current.error.missingVariables as name, index (name)}{index > 0 ? ', ' : ' '}<code>{name}</code>{/each}
      {:else}
        {t('response.refused.hint')}
      {/if}
    </StateNote>
  {:else}
    <EmptyState title={t('response.empty.title')} hint={t('response.empty.hint')} />
  {/if}
</div>

<style>
  .panel {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--content);
  }
</style>
