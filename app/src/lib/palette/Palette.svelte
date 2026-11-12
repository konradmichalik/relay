<script lang="ts">
  // Command palette (⌘K, concept §6.8): an ARIA combobox over one listbox with three groups.
  // Focus stays in the input; arrows move `aria-activedescendant`. ⎋ returns focus to where it was.
  import { COMMAND_IDS, hasHandler } from '../commands';
  import { describeSource } from '../editor/variables';
  import { t, type MessageKey } from '../i18n';
  import { methodColor } from '../response/status';
  import type { AppState } from '../state/app.svelte';
  import { shortcutLabel } from '../state/keys';
  import { commandItems, endpointItems, rankItems, requestItems, variableItems, type PaletteItem } from './items';

  let { app }: { app: AppState } = $props();

  let dialog: HTMLDialogElement | undefined = $state();
  let input: HTMLInputElement | undefined = $state();
  let list: HTMLDivElement | undefined = $state();
  let query = $state('');
  let active = $state(0);
  let returnTo: HTMLElement | null = null;

  const open = $derived(app.palette.open);

  const items = $derived.by<PaletteItem[]>(() => {
    if (!open) {
      return [];
    }
    const files = app.workspace.workspace?.files ?? [];
    // The palette itself is not a destination, and commands nobody handles would do nothing.
    const commands = COMMAND_IDS.filter((id) => id !== 'view.jumpTo' && hasHandler(id));
    return [
      ...requestItems(files, (path) => app.tabs.get(path)?.outline ?? app.workspace.outlines[path] ?? null),
      ...endpointItems(app.specs.endpoints, app.specs.matches),
      ...commandItems(commands, (id) => t(`menu.${id}` as MessageKey), shortcutLabel),
      ...variableItems(app.palette.variables, (info) => (info.source ? describeSource(info.source) : '')),
    ];
  });
  const groups = $derived(rankItems(items, query));
  const flat = $derived(groups.flatMap((group) => group.items));
  // Results can shrink under the highlight while outlines and variables arrive.
  const current = $derived(Math.min(active, flat.length - 1));
  const activeId = $derived(current >= 0 ? `palette-option-${current}` : undefined);
  const announcement = $derived(flat.length === 1 ? t('palette.result') : t('palette.results', { count: String(flat.length) }));

  $effect(() => {
    if (!dialog) {
      return;
    }
    if (open && !dialog.open) {
      returnTo = document.activeElement instanceof HTMLElement ? document.activeElement : null;
      query = '';
      active = 0;
      // jsdom has no showModal; the open attribute keeps the palette testable there.
      if (typeof dialog.showModal === 'function') {
        dialog.showModal();
      } else {
        dialog.setAttribute('open', '');
      }
      input?.focus();
    } else if (!open && dialog.open) {
      dialog.close?.();
      dialog.removeAttribute('open');
    }
  });

  $effect(() => {
    if (activeId) {
      list?.querySelector(`#${activeId}`)?.scrollIntoView?.({ block: 'nearest' });
    }
  });

  function close(restoreFocus: boolean): void {
    if (!app.palette.open) {
      return;
    }
    app.palette.close();
    if (restoreFocus && returnTo?.isConnected) {
      returnTo.focus();
    }
    returnTo = null;
  }

  function choose(item: PaletteItem | undefined): void {
    if (!item) {
      return;
    }
    // A request moves focus into the editor itself; everything else continues where it was.
    close(item.kind !== 'request' && item.kind !== 'endpoint');
    void app.choosePaletteItem(item);
  }

  function onInput(): void {
    active = 0;
  }

  function onKey(event: KeyboardEvent): void {
    const last = flat.length - 1;
    const moves: Record<string, number> = {
      ArrowDown: current >= last ? 0 : current + 1,
      ArrowUp: current <= 0 ? Math.max(0, last) : current - 1,
      // Home and End belong to the text field while it has text to move through.
      ...(query === '' ? { Home: 0, End: Math.max(0, last) } : {}),
    };
    if (event.key in moves) {
      active = moves[event.key];
    } else if (event.key === 'Enter' && event.altKey && !event.isComposing) {
      // ⌥↵ on an endpoint always creates a request, even when one exists (concept §7.4).
      const item = flat[current];
      if (item?.kind !== 'endpoint') return;
      close(false);
      void app.createRequest(item.endpoint);
    } else if (event.key === 'Enter' && !event.isComposing) {
      choose(flat[current]);
    } else if (event.key === 'Escape') {
      close(true);
    } else if (event.key === 'Tab') {
      // Nothing else in the palette takes focus; Tab must not leave it behind the modal.
    } else {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
  }

  function onCancel(event: Event): void {
    event.preventDefault();
    close(true);
  }

  function onBackdrop(event: MouseEvent): void {
    if (event.target === dialog) {
      close(true);
    }
  }

  function indexOf(item: PaletteItem): number {
    return flat.indexOf(item);
  }
</script>

<!-- svelte-ignore a11y_click_events_have_key_events, a11y_no_noninteractive_element_interactions -->
<dialog bind:this={dialog} class="palette" aria-label={t('palette.label')} oncancel={onCancel} onclick={onBackdrop}>
  {#if open}
    <div class="field">
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" aria-hidden="true">
        <circle cx="11" cy="11" r="7" />
        <path d="m20 20-3.5-3.5" />
      </svg>
      <input
        bind:this={input}
        bind:value={query}
        type="text"
        role="combobox"
        aria-label={t('palette.input')}
        aria-expanded="true"
        aria-controls="palette-list"
        aria-autocomplete="list"
        aria-activedescendant={activeId}
        placeholder={t('palette.placeholder')}
        autocomplete="off"
        autocapitalize="off"
        spellcheck="false"
        oninput={onInput}
        onkeydown={onKey}
      />
    </div>

    <div bind:this={list} id="palette-list" class="list" role="listbox" aria-label={t('palette.label')}>
      {#each groups as group (group.group)}
        <div class="group" role="group" aria-labelledby={`palette-group-${group.group}`}>
          <div id={`palette-group-${group.group}`} class="heading" aria-hidden="true">{t(`palette.group.${group.group}`)}</div>
          {#each group.items as item (item.id)}
            {@const index = indexOf(item)}
            <!-- svelte-ignore a11y_click_events_have_key_events -->
            <div
              id={`palette-option-${index}`}
              class="option"
              role="option"
              tabindex="-1"
              aria-selected={index === current}
              onpointermove={() => (active = index)}
              onmousedown={(event) => event.preventDefault()}
              onclick={() => choose(item)}
            >
              {#if item.kind === 'request'}
                <span class="method" data-method={methodColor(item.method)}>{item.method}</span>
                <span class="label">{item.label}</span>
                <span class="detail">{item.detail}</span>
              {:else if item.kind === 'endpoint'}
                <span class="method" data-method={methodColor(item.endpoint.method)}>{item.endpoint.method}</span>
                <span class="label code">{item.label}</span>
                {#if item.endpoint.summary}<span class="value muted">{item.endpoint.summary}</span>{/if}
                {#if item.endpoint.deprecated}<span class="tag">{t('spec.deprecated')}</span>{/if}
                <span class="detail">
                  {item.requests.length === 0
                    ? t('palette.endpoint.none')
                    : item.requests.length === 1
                      ? t('palette.endpoint.one')
                      : t('palette.endpoint.many', { count: String(item.requests.length) })}
                </span>
              {:else if item.kind === 'command'}
                <span class="label">{item.label}</span>
                {#if item.shortcut}
                  <kbd>{item.shortcut}</kbd>
                {/if}
              {:else}
                <span class="label code">{item.label}</span>
                {#if item.value === null}
                  <span class="value muted">{t('palette.variable.atSend')}</span>
                {:else}
                  <span class="value code">{item.value}</span>
                {/if}
                {#if item.masked}
                  <span class="tag">{t('palette.variable.private')}</span>
                {/if}
                <span class="detail">{item.detail}</span>
              {/if}
            </div>
          {/each}
        </div>
      {/each}
    </div>

    {#if flat.length === 0}
      <p class="empty">{t('palette.empty', { query: query.trim() })}</p>
    {/if}

    <div class="visually-hidden" role="status">{announcement}</div>

    <footer aria-hidden="true">
      <span><kbd>↑</kbd><kbd>↓</kbd> {t('palette.hint.move')}</span>
      <span><kbd>↵</kbd> {t('palette.hint.choose')}</span>
      {#if flat[current]?.kind === 'endpoint'}<span><kbd>⌥↵</kbd> {t('palette.hint.create')}</span>{/if}
      <span><kbd>esc</kbd> {t('palette.hint.close')}</span>
      <span class="filters">{t('palette.hint.filters')}</span>
    </footer>
  {/if}
</dialog>

<style>
  .palette {
    width: min(600px, calc(100vw - 32px));
    max-height: min(560px, calc(100vh - 96px));
    margin: 72px auto auto;
    padding: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--content);
    color: var(--text);
    box-shadow: 0 12px 32px rgb(20 23 28 / 22%);
    overflow: hidden;
  }

  .palette[open] {
    display: flex;
    flex-direction: column;
  }

  .palette::backdrop {
    background: rgb(20 23 28 / 25%);
  }

  @media (prefers-reduced-motion: no-preference) {
    .palette[open] {
      animation: rl-in var(--duration-fast) var(--ease) both;
    }
  }

  .field {
    display: flex;
    flex: none;
    align-items: center;
    gap: 8px;
    height: 44px;
    padding: 0 14px;
    border-bottom: 1px solid var(--line);
    color: var(--muted);
  }

  .field input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    color: var(--ink);
    font: inherit;
    font-size: var(--text-l);
    outline: none;
  }

  .field input::placeholder {
    color: var(--muted);
  }

  .list {
    flex: 1 1 auto;
    min-height: 0;
    padding: 4px;
    overflow-y: auto;
  }

  .group + .group {
    margin-top: 4px;
    padding-top: 4px;
    border-top: 1px solid var(--line);
  }

  .heading {
    padding: 6px 8px 4px;
    color: var(--muted);
    font-size: var(--text-s);
    font-weight: 600;
  }

  .option {
    display: flex;
    align-items: center;
    gap: 8px;
    min-height: var(--row-height);
    padding: 3px 8px;
    border-radius: var(--radius-s);
    color: var(--ink);
    cursor: default;
  }

  /* Selection is shown by a filled row and a bar, not by colour alone. */
  .option[aria-selected='true'] {
    background: var(--selection);
    box-shadow: inset 2px 0 0 var(--action);
  }

  .label {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .code {
    font-family: var(--font-code);
    font-size: var(--text-code);
  }

  .value {
    flex: 0 1 auto;
    min-width: 0;
    overflow: hidden;
    color: var(--text);
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .muted {
    color: var(--muted);
    font-size: var(--text-s);
  }

  .tag {
    flex: none;
    padding: 0 5px;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    color: var(--muted);
    font-size: var(--text-s);
  }

  /* The highlighted row is filled with the border colour. */
  .option[aria-selected='true'] .tag {
    border-color: var(--muted);
  }

  .detail {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    color: var(--muted);
    font-size: var(--text-s);
    text-align: right;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .option kbd {
    margin-left: auto;
    color: var(--muted);
    font-size: var(--text-s);
  }

  /* The colour comes from the global `[data-method]` rules, as in the sidebar. */
  .method {
    flex: none;
    width: 52px;
    font-family: var(--font-code);
    font-size: var(--text-s);
  }

  .empty {
    margin: 0;
    padding: 16px;
    color: var(--muted);
    text-align: center;
  }

  footer {
    display: flex;
    flex: none;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 14px;
    padding: 6px 14px;
    border-top: 1px solid var(--line);
    background: var(--bar);
    color: var(--muted);
    font-size: var(--text-s);
  }

  footer kbd {
    margin-right: 2px;
    font-size: var(--text-s);
  }

  .filters {
    margin-left: auto;
    font-family: var(--font-code);
  }

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }

  @media (forced-colors: active) {
    .option[aria-selected='true'] {
      outline: 2px solid Highlight;
    }
  }
</style>
