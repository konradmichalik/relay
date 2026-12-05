<script lang="ts">
  import { tick } from 'svelte';
  import { t } from '../i18n';
  import EmptyState from '../shell/EmptyState.svelte';
  import DocsView from '../spec/DocsView.svelte';
  import type { ResponsePanelProps } from '../views';
  import { type DiffTab, diffCurrent } from './diff';
  import { formatDuration } from './format';
  import ResponseHeader from './ResponseHeader.svelte';
  import MissingVariables from './MissingVariables.svelte';
  import ResponseView from './ResponseView.svelte';
  import { displayedPosition, isTypingTarget, nextPosition, previousPosition, schemaSummary, shownLabel, shownResponse } from './shown';
  import StateNote from './StateNote.svelte';
  import { errorLook, phaseLabel } from './status';
  import StatusRow from './StatusRow.svelte';

  let {
    state: current,
    history,
    position,
    onNavigate,
    onCancel,
    historyBodyUrl,
    onSaveBody,
    onShowFile,
    missing,
    lastRun = null,
    onInsertSchemaCheck,
    spec = null,
    diffHistory,
  }: ResponsePanelProps = $props();

  const total = $derived(history?.entries.length ?? 0);
  const hasLive = $derived(current.kind === 'done');
  const shown = $derived(shownResponse(current, history, position, historyBodyUrl));
  const previous = $derived(previousPosition(position, total, hasLive));
  const next = $derived(nextPosition(position, total, hasLive));
  const browsing = $derived(position !== null && shown !== null);
  const method = $derived(shown?.method ?? (current.kind === 'sending' ? current.method : null));
  const url = $derived(shown?.url ?? (current.kind === 'sending' ? current.url : null));

  // The Diff tab stays chosen while `[` and `]` step through history, which re-creates the view.
  let diffOpen = $state(false);
  const diffTab = $derived.by<DiffTab | null>(() => {
    const at = diffCurrent(position, total, hasLive);
    if (!history || at === null || !diffHistory) return null;
    const key = history.key;
    return {
      source: { history, current: at, load: (currentId, baseId) => diffHistory(key, currentId, baseId) },
      open: diffOpen,
      onOpen: (open) => (diffOpen = open),
    };
  });

  // One live region for the whole panel: it announces the start and the outcome of a send, never the
  // elapsed time or each phase, which change faster than a screen reader can speak them.
  const announcement = $derived.by(() => {
    if (current.kind === 'sending') {
      return t('response.sending.announce');
    }
    if (current.kind === 'refused') {
      return t('response.announce', { label: t('response.error.notSent') });
    }
    if (browsing && shown && position !== null) {
      return t('response.history.announce', { n: String(position), m: String(total), label: shownLabel(shown) });
    }
    const live = current.kind === 'done' ? shownResponse(current, null, null, historyBodyUrl) : null;
    if (!live) {
      return '';
    }
    const aborted = live.status !== null && live.error !== null && errorLook(live.error).scope === 'script';
    const departs = live.schema?.status === 'deviates' || live.schema?.status === 'undocumentedStatus';
    const label = [
      shownLabel(live),
      aborted ? t('response.error.handlerAborted') : null,
      departs && live.schema ? schemaSummary(live.schema, live.status) : null,
    ]
      .filter((part) => part !== null)
      .join(', ');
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

  let panel: HTMLDivElement | undefined = $state();

  /** A step re-renders the response; focus that sat in it moves to the history buttons instead of the page. */
  function navigate(target: number | null, older: boolean): void {
    const hadFocus = panel?.contains(document.activeElement) ?? false;
    onNavigate(target);
    void tick().then(() => {
      const lost = document.activeElement === null || document.activeElement === document.body || (document.activeElement as HTMLButtonElement).disabled;
      if (!hadFocus || !lost) {
        return;
      }
      const buttons = [...(panel?.querySelectorAll<HTMLButtonElement>('.history button') ?? [])];
      const preferred = older ? buttons : buttons.reverse();
      preferred.find((button) => !button.disabled)?.focus();
    });
  }

  /** `[` older, `]` newer; returns whether the key was used. Exported so the shell can forward keys. */
  export function handleKey(event: KeyboardEvent): boolean {
    if (event.metaKey || event.ctrlKey || event.altKey || event.defaultPrevented || isTypingTarget(event.target)) {
      return false;
    }
    if (event.key === '[' && previous !== undefined) {
      navigate(previous, true);
      return true;
    }
    if (event.key === ']' && next !== undefined) {
      navigate(next, false);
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

<div class="panel" bind:this={panel}>
  <h2 class="visually-hidden">{t('response.label')}</h2>
  <p class="visually-hidden" aria-live="polite" aria-atomic="true">{announcement}</p>
  <ResponseHeader
    {method}
    {url}
    position={browsing ? position : displayedPosition(null, total, hasLive)}
    {total}
    onPrevious={previous === undefined ? null : () => navigate(previous, true)}
    onNext={next === undefined ? null : () => navigate(next, false)}
    {lastRun}
  />

  {#if shown && (browsing || current.kind === 'done')}
    {#key `${position}:${shown.url}:${shown.bodyUrl}`}
      <ResponseView {shown} onLatest={() => navigate(null, false)} {onSaveBody} {onShowFile} {onInsertSchemaCheck} {spec} {diffTab} />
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
  {:else if spec}
    <!-- Before the first send the panel already explains the request from the spec. -->
    <div class="idle-docs" role="region" aria-label={t('spec.docs.label')}>
      <p class="idle-hint">{t('response.empty.hint')}</p>
      <DocsView match={spec.match} docs={spec.docs} onChoose={spec.onChoose} />
    </div>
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

  .idle-docs {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }

  .idle-hint {
    margin: 0;
    padding: 8px 16px;
    border-bottom: 1px solid var(--line);
    font-size: var(--text-s);
    color: var(--muted);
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
