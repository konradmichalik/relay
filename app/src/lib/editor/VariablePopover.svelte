<script lang="ts">
  import { t } from '../i18n';
  import type { VariableInfo } from '../ipc/contract';
  import { describeSource } from './variables';

  let { info }: { info: VariableInfo } = $props();

  const missing = $derived(info.source === null && !info.blockedByTrust);
</script>

<!-- The resolution chain of the Variables board, cut down to one name: value, winner, overridden. -->
<div class="variable" role="tooltip">
  <span class="name">{`{{${info.name}}}`}</span>
  {#if info.blockedByTrust}
    <span class="state">{t('editor.variable.blocked')}</span>
  {:else if missing}
    <span class="state">{t('editor.variable.missing')}</span>
    <span class="hint">{t('editor.variable.missingHint')}</span>
  {:else if info.value === null}
    <span class="hint">{t('editor.variable.atSend')}</span>
  {:else}
    <span class="value">{info.value}</span>
    {#if info.masked}
      <span class="hint">{t('editor.variable.masked')}</span>
    {/if}
  {/if}
  {#if info.source}
    <ol class="chain">
      <li class="winner">
        <span class="mark" aria-hidden="true"></span>
        <span>{describeSource(info.source)}</span>
      </li>
      {#each info.overrides as source, i (i)}
        <li>
          <span class="mark" aria-hidden="true"></span>
          <span>{describeSource(source)} · {t('editor.variable.overridden')}</span>
        </li>
      {/each}
    </ol>
  {/if}
</div>

<style>
  .variable {
    display: flex;
    flex-direction: column;
    gap: 6px;
    max-width: 420px;
    padding: 10px 12px;
    font: var(--text-m)/1.5 var(--font-ui);
    color: var(--text);
    user-select: none;
    -webkit-user-select: none;
  }

  .name {
    font: 600 var(--text-code)/1.5 var(--font-code);
    color: var(--ink);
  }

  .value {
    padding: 4px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    font: var(--text-code)/1.5 var(--font-code);
    color: var(--ink);
    word-break: break-all;
    user-select: text;
    -webkit-user-select: text;
  }

  .state {
    font-weight: 600;
    color: var(--risk-text);
  }

  .hint {
    font-size: var(--text-s);
    color: var(--muted);
  }

  .chain {
    display: flex;
    flex-direction: column;
    margin: 2px 0 0;
    padding: 0;
    list-style: none;
    font-size: var(--text-s);
    color: var(--muted);
  }

  .chain li {
    position: relative;
    display: flex;
    align-items: baseline;
    gap: 8px;
    padding-bottom: 4px;
  }

  /* The connector between marks, as on the board. */
  .chain li:not(:last-child)::before {
    content: '';
    position: absolute;
    top: 14px;
    bottom: -2px;
    left: 3.5px;
    width: 1px;
    background: var(--line);
  }

  .mark {
    flex: none;
    width: 8px;
    height: 8px;
    box-sizing: border-box;
    border: 1.5px solid var(--muted);
    border-radius: 2px;
    transform: translateY(-1px);
  }

  .winner {
    color: var(--ink);
  }

  .winner .mark {
    border: none;
    background: var(--ink);
  }

  @media (prefers-reduced-motion: no-preference) {
    .variable {
      animation: rise var(--duration-fast) var(--ease) both;
    }
  }

  @keyframes rise {
    from {
      opacity: 0;
      transform: translateY(3px);
    }
  }

  @media (forced-colors: active) {
    .winner .mark {
      background: CanvasText;
    }
  }
</style>
