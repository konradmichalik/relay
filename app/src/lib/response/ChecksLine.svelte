<script lang="ts">
  import { t } from '../i18n';
  import type { MessageKey } from '../i18n';
  import type { Check } from '../ipc/contract';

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
        <svg class="glyph" class:risk={failed > 0} width="13" height="13" viewBox="0 0 24 24" aria-hidden="true">
          {#if failed > 0}
            <path d="M6 6l12 12M18 6L6 18" />
          {:else}
            <path class="draw" d="M5 12.5l4.5 4.5L19 7" />
          {/if}
        </svg>
      {/if}
      <span class="text" class:risk={failed > 0}>{summary}</span>
      {#if globalsSet.length > 0}
        <span class="globals">· {t('response.checks.globals', { names: globalsSet.join(', ') })}</span>
      {/if}
      <svg class="chevron" class:open width="11" height="11" viewBox="0 0 24 24" aria-hidden="true"><path d="M6 9l6 6 6-6" /></svg>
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
    flex: 0 0 auto;
    fill: none;
    stroke: var(--ok);
    stroke-width: 2.5;
    stroke-linecap: round;
    stroke-linejoin: round;
  }

  .glyph.risk {
    stroke: var(--risk);
  }

  .chevron {
    margin-left: auto;
    stroke: var(--muted);
    stroke-width: 2;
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

  /* Concept §6.5: check marks draw. */
  @media (prefers-reduced-motion: no-preference) {
    @keyframes draw {
      from {
        stroke-dashoffset: 24;
      }
      to {
        stroke-dashoffset: 0;
      }
    }

    .draw {
      stroke-dasharray: 24;
      animation: draw var(--duration-slow) var(--ease) 200ms both;
    }
  }
</style>
