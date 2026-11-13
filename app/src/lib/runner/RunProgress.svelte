<script lang="ts">
  // Segmented progress bar (concept §6.5): one segment per request, coloured and marked with the
  // glyph of its status. The counts next to it carry the same information as text.
  import { t } from '../i18n';
  import { ROW_GLYPHS, type RunnerRow } from '../state/runner';
  import { tooltip } from '../ui/tooltip';

  let { rows }: { rows: RunnerRow[] } = $props();

  const done = $derived(rows.filter((row) => row.status !== 'pending' && row.status !== 'running').length);
</script>

<div
  class="bar"
  role="progressbar"
  aria-label={t('runner.progress', { done: String(done), total: String(rows.length) })}
  aria-valuemin={0}
  aria-valuemax={rows.length}
  aria-valuenow={done}
>
  {#each rows as row (row.planned.id)}
    <span class="segment" data-status={row.status} use:tooltip={`${row.planned.name ?? row.planned.id}: ${t(`runner.status.${row.status}`)}`} aria-hidden="true">
      <span class:rl-spin={row.status === 'running'}>{ROW_GLYPHS[row.status]}</span>
    </span>
  {/each}
</div>

<style>
  .bar {
    display: flex;
    gap: 2px;
    height: 14px;
    min-width: 0;
  }

  .segment {
    flex: 1 1 0;
    min-width: 3px;
    display: flex;
    align-items: center;
    justify-content: center;
    overflow: hidden;
    border-radius: 2px;
    background: var(--selection);
    color: var(--muted);
    font-size: 10px;
    font-weight: 700;
    line-height: 1;
  }

  .segment span {
    display: inline-block;
  }

  .segment[data-status='running'] {
    background: var(--muted);
    color: var(--content);
  }

  .segment[data-status='passed'] {
    background: var(--ok);
    color: #fff;
  }

  .segment[data-status='failed'],
  .segment[data-status='error'] {
    background: var(--risk);
    color: #fff;
  }

  /* Not run: an outline, so it differs from pending without relying on colour. */
  .segment[data-status='notRun'] {
    background: transparent;
    box-shadow: inset 0 0 0 1px var(--line);
  }

  @media (prefers-reduced-motion: no-preference) {
    .segment {
      transition: background-color var(--duration-base) var(--ease);
    }
  }
</style>
