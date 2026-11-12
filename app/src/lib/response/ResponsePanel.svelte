<script lang="ts">
  import { t } from '../i18n';
  import EmptyState from '../shell/EmptyState.svelte';
  import type { ResponsePanelProps } from '../views';
  import { formatDuration } from './format';
  import ResponseHeader from './ResponseHeader.svelte';
  import MissingVariables from './MissingVariables.svelte';
  import ResponseView from './ResponseView.svelte';
  import { displayedPosition, isTypingTarget, nextPosition, previousPosition, shownLabel, shownResponse } from './shown';
  import StateNote from './StateNote.svelte';
  import { errorLook, phaseLabel } from './status';
  import StatusRow from './StatusRow.svelte';

  let { state: current, history, position, onNavigate, onCancel, historyBodyUrl, onSaveBody, missing, lastRun = null }: ResponsePanelProps =
    $props();

  const total = $derived(history?.entries.length ?? 0);
  const hasLive = $derived(current.kind === 'done');
  const shown = $derived(shownResponse(current, history, position, historyBodyUrl));
  const previous = $derived(previousPosition(position, total, hasLive));
  const next = $derived(nextPosition(position, total, hasLive));
  const browsing = $derived(position !== null && shown !== null);
  const method = $derived(shown?.method ?? (current.kind === 'sending' ? current.method : null));
  const url = $derived(shown?.url ?? (current.kind === 'sending' ? current.url : null));

  // One live region for the whole panel: it announces the start and the outcome of a send, never the
  // elapsed time or each phase, which change faster than a screen reader can speak them.
  const announcement = $derived.by(() => {
    if (current.kind === 'sending') {
      return t('response.sending.announce');
    }
    if (current.kind === 'refused') {
      return t('response.announce', { label: t('response.error.notSent') });
    }
    const live = current.kind === 'done' ? shownResponse(current, null, null, historyBodyUrl) : null;
    if (!live) {
      return '';
    }
    const aborted = live.status !== null && live.error !== null && errorLook(live.error).scope === 'script';
    const label = aborted ? `${shownLabel(live)}, ${t('response.error.handlerAborted')}` : shownLabel(live);
    return t('response.announce', { label });
  });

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
  <p class="visually-hidden" aria-live="polite" aria-atomic="true">{announcement}</p>
  <ResponseHeader
    {method}
    {url}
    position={browsing ? position : displayedPosition(null, total, hasLive)}
    {total}
    onPrevious={previous === undefined ? null : () => onNavigate(previous)}
    onNext={next === undefined ? null : () => onNavigate(next)}
    {lastRun}
  />

  {#if shown && (browsing || current.kind === 'done')}
    {#key `${position}:${shown.url}:${shown.bodyUrl}`}
      <ResponseView {shown} onLatest={() => onNavigate(null)} {onSaveBody} />
    {/key}
  {:else if current.kind === 'sending'}
    <StatusRow tone={null} label={t(phaseLabel(current.phase))} busy>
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
    {#if missing && current.error.missingVariables?.length}
      {#key current.error}
        <MissingVariables names={current.error.missingVariables} {...missing} />
      {/key}
    {/if}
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

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
