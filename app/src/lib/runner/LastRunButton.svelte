<script lang="ts">
  // "Last run" in the response header: the runner keeps its last run after "‹ Response" or ⎋.
  import { t } from '../i18n';
  import { OUTCOME_GLYPHS } from '../state/runner';
  import type { LastRunLink } from '../views';
  import { tooltip } from '../ui/tooltip';

  let { link }: { link: LastRunLink } = $props();

  const label = $derived(t('runner.lastRun.label', { label: link.label, outcome: t(`runner.outcome.${link.outcome}`) }));
</script>

<button type="button" class="last-run" aria-label={label} use:tooltip={label} onclick={link.onOpen}>
  <span class="glyph" data-outcome={link.outcome} aria-hidden="true">{OUTCOME_GLYPHS[link.outcome]}</span>
  {t('runner.lastRun')}
</button>

<style>
  .last-run {
    flex: 0 0 auto;
    display: flex;
    align-items: center;
    gap: 6px;
    height: 24px;
    padding: 0 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--content);
    color: var(--ink);
    font-family: var(--font-ui);
    font-size: var(--text-m);
    white-space: nowrap;
  }

  .glyph {
    font-weight: 700;
  }

  .glyph[data-outcome='passed'] {
    color: var(--ok-text);
  }

  .glyph[data-outcome='failed'],
  .glyph[data-outcome='refused'] {
    color: var(--risk-text);
  }

  .glyph[data-outcome='running'],
  .glyph[data-outcome='cancelled'] {
    color: var(--muted);
  }
</style>
