<script lang="ts">
  // The runner (concept §6.3, D9): shown in place of the response panel while a file or folder
  // runs and afterwards, until "‹ Response" or ⎋. One live region announces start and outcome.
  import { t } from '../i18n';
  import Icon from '../icons/Icon.svelte';
  import { formatDuration } from '../response/format';
  import { countRows, failedIds, type RunCounts } from '../state/runner';
  import type { RunnerPanelProps } from '../views';
  import RunnerResults from './RunnerResults.svelte';
  import RunProgress from './RunProgress.svelte';
  import { tooltip } from '../ui/tooltip';

  let {
    run,
    bail,
    onBail,
    failuresOnly,
    onFailuresOnly,
    requestFor,
    onBack,
    onCancel,
    onRerunFailed,
    onRunAgain,
    onExportJunit,
    onOpenRow,
    copy,
  }: RunnerPanelProps = $props();

  let copied = $state<'idle' | 'copied' | 'failed'>('idle');

  const counts = $derived(countRows(run.rows));
  const running = $derived(run.phase === 'starting' || run.phase === 'running');
  const finished = $derived(run.phase === 'finished');
  const failures = $derived(failedIds(run).length);
  const stoppedByBail = $derived(finished && !run.cancelled && run.bail && counts.notRun > 0);

  function countsText(c: RunCounts): string {
    const parts: [number, Parameters<typeof t>[0]][] = [
      [c.passed, 'runner.counts.passed'],
      [c.failed, 'runner.counts.failed'],
      [c.errors, c.errors === 1 ? 'runner.counts.errorOne' : 'runner.counts.errors'],
      [c.pending, 'runner.counts.pending'],
      [c.notRun, 'runner.counts.notRun'],
    ];
    return parts
      .filter(([count]) => count > 0)
      .map(([count, key]) => t(key, { count: String(count) }))
      .join(' · ');
  }

  const announcement = $derived.by(() => {
    if (run.phase === 'refused') return t('runner.announce.refused', { label: run.label });
    if (!finished) return t('runner.announce.start', { label: run.label });
    const key = run.cancelled ? 'runner.announce.cancelled' : 'runner.announce.done';
    // Counts are read once the run finished, so the region does not speak every row.
    return t(key, { label: run.label, counts: countsText(countRows(run.rows)) });
  });

  async function copyCommand(command: string): Promise<void> {
    try {
      await copy(command);
      copied = 'copied';
    } catch {
      copied = 'failed';
    }
    setTimeout(() => (copied = 'idle'), 2000);
  }
</script>

<div class="runner" aria-label={t('runner.label')} role="region">
  <p class="visually-hidden" aria-live="polite" aria-atomic="true">{announcement}</p>
  <div class="header">
    <button type="button" class="back" aria-label={t('runner.back.label')} use:tooltip={t('runner.back.label')} onclick={onBack}>
      <span aria-hidden="true">‹</span>
      {t('runner.back')}
    </button>
    <h2 class="label" use:tooltip={run.paths.join('\n')}>{run.label}</h2>
    <span class="environment">{run.environment ?? t('runner.environment.none')}</span>
    {#if finished && run.summary}
      <span class="duration">{formatDuration(run.summary.run.durationMs)}</span>
    {/if}
  </div>

  {#if run.phase === 'refused' && run.refusal}
    <div class="refused">
      {#if run.refusal.kind === 'usage.no_requests'}
        <h3>{t('runner.noRequests.title')}</h3>
        <p>{t('runner.noRequests.hint')} <code class="selectable">{run.paths.join(', ')}</code></p>
      {:else}
        <h3>{t('run.refused', { name: run.label })}</h3>
        <pre class="selectable">{run.refusal.message}</pre>
      {/if}
      <div class="actions">
        <button type="button" aria-label={t('runner.runAgain')} use:tooltip={t('runner.runAgain')} onclick={onRunAgain}>
          <Icon name="reload" size={14} />{t('runner.runAgain.short')}
        </button>
      </div>
    </div>
  {:else}
    <div class="summary">
      <RunProgress rows={run.rows} />
      <p class="counts">
        {#if run.phase === 'starting'}
          {t('runner.starting')}
        {:else}
          {countsText(counts)}
        {/if}
        {#if run.cancelled}
          <span class="note">{t('runner.cancelled')}</span>
        {:else if stoppedByBail}
          <span class="note">{t('runner.stopped')}</span>
        {/if}
      </p>
    </div>

    <div class="toolbar">
      {#if running}
        <button type="button" onclick={onCancel}><Icon name="player-stop" size={14} />{t('runner.cancel')}</button>
      {:else}
        <button type="button" aria-label={t('runner.runAgain')} use:tooltip={t('runner.runAgain')} onclick={onRunAgain}>
          <Icon name="reload" size={14} />{t('runner.runAgain.short')}
        </button>
        <button type="button" aria-label={t('runner.rerunFailed')} use:tooltip={t('runner.rerunFailed')} disabled={failures === 0} onclick={onRerunFailed}>
          <Icon name="refresh-alert" size={14} />{t('runner.rerunFailed.short')}
        </button>
        <button type="button" aria-label={t('runner.export')} use:tooltip={t('runner.export')} disabled={run.runId === null} onclick={onExportJunit}>
          <Icon name="file-export" size={14} />{t('runner.export.short')}
        </button>
      {/if}
      <span class="spacer"></span>
      <label class="check">
        <input type="checkbox" checked={failuresOnly} onchange={(event) => onFailuresOnly(event.currentTarget.checked)} />
        <Icon name="filter" size={14} />{t('runner.failuresOnly')}
      </label>
      <label class="check">
        <input type="checkbox" checked={bail} onchange={(event) => onBail(event.currentTarget.checked)} />
        <Icon name="hand-stop" size={14} />{t('runner.bail')}
      </label>
    </div>

    <div class="results" role="group" aria-label={t('runner.results')}>
      {#if run.rows.length > 0}
        <RunnerResults rows={run.rows} {failuresOnly} {requestFor} {onOpenRow} />
      {/if}
    </div>
  {/if}

  <div class="command">
    <span class="command-label">{t('runner.command.label')}</span>
    <code class="selectable">{run.command ?? ''}</code>
    <button type="button" aria-label={t('runner.command.copyLabel')} disabled={run.command === null} onclick={() => run.command && void copyCommand(run.command)}>
      <Icon name={copied === 'copied' ? 'check' : 'copy'} size={14} />{copied === 'copied' ? t('runner.command.copied') : t('runner.command.copy')}
    </button>
    <span class="visually-hidden" role="status">
      {copied === 'copied' ? t('runner.command.copied') : copied === 'failed' ? t('runner.command.copyFailed') : ''}
    </span>
  </div>
</div>

<style>
  .runner {
    flex: 1;
    min-width: 0;
    min-height: 0;
    display: flex;
    flex-direction: column;
    background: var(--content);
  }

  .header {
    flex: 0 0 var(--bar-height);
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding: 0 12px 0 8px;
    border-bottom: 1px solid var(--line);
    background: var(--raised);
  }

  .back {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 4px;
    height: 24px;
    padding: 0 6px;
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    color: var(--ink);
    font-size: var(--text-m);
  }

  .back span {
    font-size: var(--text-l);
  }

  .label {
    flex: 0 1 auto;
    min-width: 0;
    margin: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--ink);
    font-size: var(--text-l);
    font-weight: 600;
  }

  .environment {
    flex: 0 0 auto;
    padding: 1px 6px;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    color: var(--text);
    font-size: var(--text-s);
  }

  .duration {
    margin-left: auto;
    color: var(--muted);
    font-family: var(--font-code);
    font-size: var(--text-s);
  }

  .summary {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 10px 16px 8px;
  }

  .counts {
    margin: 0;
    color: var(--text);
    font-family: var(--font-code);
    font-size: var(--text-m);
  }

  .note {
    margin-left: 8px;
    color: var(--muted);
    font-family: var(--font-ui);
  }

  .toolbar {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
    padding: 0 16px 8px;
    border-bottom: 1px solid var(--line);
  }

  .spacer {
    flex: 1;
  }

  button:not(.back) {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: var(--control-height);
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
    font-size: var(--text-m);
    white-space: nowrap;
  }

  button:disabled {
    color: var(--muted);
  }

  .check {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--text);
    font-size: var(--text-m);
    white-space: nowrap;
  }

  .results {
    flex: 1;
    min-height: 0;
    overflow: auto;
    padding-bottom: 8px;
  }

  .refused {
    flex: 1;
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 16px;
    font-size: var(--text-m);
  }

  .refused h3 {
    margin: 0;
    color: var(--ink);
    font-size: var(--text-l);
  }

  .refused p,
  .refused pre {
    margin: 0;
  }

  .refused pre {
    white-space: pre-wrap;
    font-family: var(--font-code);
    font-size: var(--text-s);
  }

  .refused code {
    color: var(--ink);
    overflow-wrap: anywhere;
  }

  .actions {
    display: flex;
    gap: 6px;
  }

  .command {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 8px;
    min-width: 0;
    padding: 6px 8px 6px 16px;
    border-top: 1px solid var(--line);
    background: var(--bar);
  }

  .command-label {
    flex: 0 0 auto;
    color: var(--muted);
    font-size: var(--text-s);
  }

  .command code {
    flex: 1;
    min-width: 0;
    overflow-wrap: anywhere;
    color: var(--ink);
    font-size: var(--text-s);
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
