<script lang="ts">
  import { t } from '../i18n';
  import type { Environment } from '../ipc/contract';
  import { environmentTone } from '../state/environment';

  let {
    environments,
    selected,
    openRequest,
    onSelect,
  }: {
    environments: Environment[];
    selected: Environment | null;
    /** Changes when ⌘E asks to open the list. */
    openRequest: number;
    onSelect: (name: string | null) => void;
  } = $props();

  let open = $state(false);
  let highlighted = $state(0);
  let list: HTMLUListElement | undefined = $state();
  let button: HTMLButtonElement | undefined = $state();

  // Index 0 is "No environment"; environments follow from 1.
  const options = $derived<(Environment | null)[]>([null, ...environments]);
  const tone = $derived(environmentTone(selected));
  const label = $derived(selected?.name ?? t('titlebar.environment.none'));
  const selectedIndex = $derived(selected ? environments.findIndex((e) => e.name === selected.name) + 1 : 0);

  let lastRequest = 0;
  $effect(() => {
    if (openRequest !== lastRequest) {
      lastRequest = openRequest;
      show();
    }
  });

  $effect(() => {
    if (open) {
      list?.focus();
    }
  });

  function show(): void {
    highlighted = selectedIndex;
    open = true;
  }

  function close(refocus: boolean): void {
    open = false;
    if (refocus) {
      button?.focus();
    }
  }

  function choose(index: number): void {
    onSelect(options[index]?.name ?? null);
    close(true);
  }

  function onListKey(event: KeyboardEvent): void {
    const last = options.length - 1;
    const moves: Record<string, number> = {
      ArrowDown: Math.min(last, highlighted + 1),
      ArrowUp: Math.max(0, highlighted - 1),
      Home: 0,
      End: last,
    };
    if (event.key in moves) {
      highlighted = moves[event.key];
    } else if (event.key === 'Enter' || event.key === ' ') {
      choose(highlighted);
    } else if (event.key === 'Escape') {
      close(true);
    } else if (event.key === 'Tab') {
      close(false);
      return;
    } else {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
  }

  function optionTone(env: Environment | null): string {
    return environmentTone(env);
  }
</script>

<div class="switcher">
  <button
    bind:this={button}
    type="button"
    class="chip"
    class:production={tone === 'risk'}
    data-tone={tone}
    aria-haspopup="listbox"
    aria-expanded={open}
    aria-label={t(tone === 'risk' ? 'titlebar.environment.production' : 'titlebar.environment', { name: label })}
    onclick={() => (open ? close(false) : show())}
  >
    {#if tone !== 'risk'}
      <span class="square" aria-hidden="true"></span>
    {/if}
    <span class="name">{label}</span>
    <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true">
      <path d="m6 9 6 6 6-6" />
    </svg>
  </button>

  {#if open}
    <!-- Closing on outside pointer presses; keyboard users close with ⎋ or Tab. -->
    <div class="backdrop" aria-hidden="true" onpointerdown={() => close(false)}></div>
    <ul
      bind:this={list}
      class="list"
      role="listbox"
      tabindex="-1"
      aria-label={t('environment.list')}
      aria-activedescendant={`env-option-${highlighted}`}
      onkeydown={onListKey}
    >
      {#each options as option, i (option?.name ?? '')}
        <li
          id={`env-option-${i}`}
          role="option"
          aria-selected={i === selectedIndex}
          class:highlighted={i === highlighted}
          data-tone={optionTone(option)}
          onpointerenter={() => (highlighted = i)}
          onclick={() => choose(i)}
          onkeydown={onListKey}
        >
          <span class="square" aria-hidden="true"></span>
          <span class="name">{option?.name ?? t('titlebar.environment.none')}</span>
          {#if option?.production}
            <span class="tag">{t('environment.production')}</span>
          {/if}
          {#if i === selectedIndex}
            <span class="check" aria-hidden="true">✓</span>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .switcher {
    position: relative;
  }

  [data-tone='none'] {
    --tone: var(--line);
  }

  [data-tone='neutral'] {
    --tone: var(--env-neutral);
  }

  [data-tone='warn'] {
    --tone: var(--warn);
  }

  [data-tone='risk'] {
    --tone: var(--risk);
  }

  .chip {
    display: flex;
    align-items: center;
    gap: 8px;
    height: var(--control-height);
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
    font-weight: 500;
  }

  /* Production is a filled chip (Foundations board), so it reads without the colour too. */
  .chip.production {
    border-color: var(--env-production);
    background: var(--env-production);
    color: #ffffff;
    font-weight: 600;
  }

  .square {
    flex: 0 0 auto;
    width: 8px;
    height: 8px;
    border-radius: 2px;
    background: var(--tone);
  }

  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 20;
  }

  .list {
    position: absolute;
    top: calc(100% + 4px);
    right: 0;
    z-index: 21;
    min-width: 200px;
    margin: 0;
    padding: 4px;
    list-style: none;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--content);
    box-shadow: 0 8px 24px rgb(20 23 28 / 16%);
  }

  li {
    display: flex;
    align-items: center;
    gap: 8px;
    height: var(--row-height);
    padding: 0 8px;
    border-radius: var(--radius-s);
    color: var(--ink);
  }

  li.highlighted {
    background: var(--selection);
  }

  li .name {
    flex: 1;
  }

  .tag {
    color: var(--risk-text);
    font-size: var(--text-s);
    font-weight: 600;
  }

  .check {
    color: var(--muted);
  }

  /* Forced colours drop backgrounds and shadows; a system-colour line keeps the state visible. */
  @media (forced-colors: active) {
    li.highlighted {
      outline: 2px solid Highlight;
      outline-offset: -2px;
    }
  }
</style>
