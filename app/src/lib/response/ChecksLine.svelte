<script lang="ts">
  import { t } from '../i18n';
  import type { MessageKey } from '../i18n';
  import type { Check } from '../ipc/contract';
  import Icon from '../icons/Icon.svelte';

  const STATUS: Record<Check['status'], { glyph: string; label: MessageKey }> = {
    passed: { glyph: '✓', label: 'response.checks.status.passed' },
    failed: { glyph: '✕', label: 'response.checks.status.failed' },
    skipped: { glyph: '–', label: 'response.checks.status.skipped' },
  };

  let { checks, globalsSet }: { checks: Check[]; globalsSet: string[] } = $props();

  const failed = $derived(checks.filter((check) => check.status === 'failed').length);
  const passed = $derived(checks.filter((check) => check.status === 'passed').length);
  // Failures open by default (MainV2 board); the user's own toggle wins until the checks change.
  let toggled = $state<boolean | null>(null);
  $effect(() => {
    void checks;
    toggled = null;
  });
  const open = $derived(toggled ?? failed > 0);
  const id = $props.id();

  const summary = $derived(
    failed > 0
      ? t('response.checks.failed', { failed: String(failed), total: String(checks.length) })
      : checks.length > 0
        ? t(passed === 1 ? 'response.checks.passedOne' : 'response.checks.passed', { count: String(passed) })
        : t('response.checks.none'),
  );
</script>

{#if checks.length > 0 || globalsSet.length > 0}
  <section class="checks" class:failing={failed > 0} aria-label={t('response.checks.label')}>
    <button type="button" class="summary rl-in" aria-expanded={open} aria-controls="{id}-list" onclick={() => (toggled = !open)}>
      {#if checks.length > 0}
        {#if failed > 0}
          <span class="glyph risk"><Icon name="x" size={13} stroke={2.5} /></span>
        {:else}
          <span class="glyph"><Icon name="check" size={13} stroke={2.5} draw /></span>
        {/if}
      {/if}
      <span class="text" class:risk={failed > 0}>{summary}</span>
      {#if globalsSet.length > 0}
        <span class="globals">· {t('response.checks.globals', { names: globalsSet.join(', ') })}</span>
      {/if}
      <span class="chevron" class:open><Icon name="chevron-down" size={11} /></span>
    </button>
    {#if open}
      <ul id="{id}-list" class="list">
        {#each checks as check, index (index)}
          <li class="rl-in">
            <span class="name">
              <span class="mark {check.status}" aria-hidden="true">{STATUS[check.status].glyph}</span>
              {check.name}
              <span class="visually-hidden">{t(STATUS[check.status].label)}</span>
            </span>
            {#if check.message}
              <span class="message selectable" class:risk={check.status === 'failed'}>{check.message}</span>
            {/if}
          </li>
        {/each}
        {#each globalsSet as name (name)}
          <li class="rl-in global">{t('response.checks.globalSet')} <code>{name}</code></li>
        {/each}
      </ul>
    {/if}
  </section>
{/if}

<style>
  .checks {
    flex: 0 0 auto;
    border-top: 1px solid var(--line);
  }

  .checks.failing .summary {
    background: color-mix(in srgb, var(--risk) 5%, var(--content));
  }

  .summary {
    width: 100%;
    height: var(--bar-height);
    display: flex;
    align-items: center;
    gap: 8px;
    padding: 0 16px;
    border: 0;
    background: transparent;
    text-align: left;
    font-size: var(--text-m);
    color: var(--ink);
  }

  .glyph,
  .chevron {
    display: inline-flex;
    flex: 0 0 auto;
  }

  .glyph {
    color: var(--ok);
  }

  .glyph.risk {
    color: var(--risk);
  }

  .chevron {
    margin-left: auto;
    color: var(--muted);
  }

  .chevron.open {
    transform: rotate(180deg);
  }

  .text.risk,
  .message.risk {
    color: var(--risk-text);
  }

  .text.risk {
    font-weight: 600;
  }

  .globals {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
    color: var(--muted);
  }

  .list {
    display: flex;
    flex-direction: column;
    gap: 8px;
    max-height: 40vh;
    margin: 0;
    padding: 4px 16px 12px 37px;
    overflow: auto;
    list-style: none;
    font-size: var(--text-m);
  }

  .list li {
    display: flex;
    flex-direction: column;
    gap: 2px;
    color: var(--ink);
  }

  .list .global {
    display: block;
    color: var(--muted);
  }

  .mark {
    display: inline-block;
    width: 14px;
    margin-left: -18px;
    font-weight: 600;
  }

  .mark.passed {
    color: var(--ok-text);
  }

  .mark.failed {
    color: var(--risk-text);
  }

  .mark.skipped {
    color: var(--muted);
  }

  .message {
    font-family: var(--font-code);
    font-size: var(--text-s);
    color: var(--muted);
    white-space: pre-wrap;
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
