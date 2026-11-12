<script lang="ts">
  // Name/value rows of the query or header section, with a draft row for a new entry. A field
  // writes into the file when it loses focus or on ↵; a draft row once focus leaves the row.
  import { tick } from 'svelte';
  import { t } from '../i18n';

  interface Row {
    name: string;
    value: string | null;
  }

  interface Props {
    kind: 'query' | 'header';
    rows: Row[];
    /** Show an empty row for a new entry (the section was just added). */
    draft: boolean;
    onDraft: (open: boolean) => void;
    onSet: (index: number, name: string, value: string | null) => void;
    onAdd: (name: string, value: string | null) => Promise<boolean>;
    onRemove: (index: number) => void;
    onMove: (from: number, to: number) => void;
  }

  let { kind, rows, draft, onDraft, onSet, onAdd, onRemove, onMove }: Props = $props();

  const nameLabel = $derived(t(kind === 'query' ? 'form.query.name' : 'form.header.name'));
  const valueLabel = $derived(t(kind === 'query' ? 'form.query.value' : 'form.header.value'));
  let draftRow: HTMLElement | undefined = $state();
  let addButton: HTMLButtonElement | undefined = $state();

  function rowName(row: Row, index: number): string {
    return row.name || t('form.row.unnamed', { n: String(index + 1) });
  }

  function changed(input: HTMLInputElement): boolean {
    return input.value !== input.dataset.committed;
  }

  function setName(index: number, input: HTMLInputElement): void {
    if (changed(input)) onSet(index, input.value, rows[index].value);
  }

  function setValue(index: number, input: HTMLInputElement): void {
    if (!changed(input)) return;
    const before = rows[index].value;
    onSet(index, rows[index].name, input.value === '' && before === null ? null : input.value);
  }

  /** ↵ writes the field without leaving it; the native change event follows only on blur. */
  function onEnter(event: KeyboardEvent, write: (input: HTMLInputElement) => void): void {
    if (event.key !== 'Enter' || event.isComposing) return;
    event.preventDefault();
    write(event.currentTarget as HTMLInputElement);
  }

  let committing = false;

  async function commitDraft(): Promise<void> {
    const [name, value] = [...(draftRow?.querySelectorAll('input') ?? [])].map((input) => input.value);
    if (!name && !value) {
      onDraft(false);
      return;
    }
    if (committing) return;
    committing = true;
    const written = await onAdd(name ?? '', kind === 'header' ? (value ?? '') : value || null).finally(() => (committing = false));
    if (written) {
      onDraft(false);
      await tick();
      addButton?.focus();
    }
  }

  function onDraftFocusOut(event: FocusEvent): void {
    if (!draftRow?.contains(event.relatedTarget as Node | null)) void commitDraft();
  }

  async function openDraft(): Promise<void> {
    onDraft(true);
    await tick();
    draftRow?.querySelector('input')?.focus();
  }
</script>

<ul class="rows">
  {#each rows as row, index (index)}
    <li class="row" aria-label={rowName(row, index)}>
      <input
        class="name"
        value={row.name}
        data-committed={row.name}
        aria-label={nameLabel}
        spellcheck="false"
        autocomplete="off"
        onchange={(e) => setName(index, e.currentTarget)}
        onkeydown={(e) => onEnter(e, (input) => setName(index, input))}
      />
      <span class="separator" aria-hidden="true">{kind === 'query' ? '=' : ':'}</span>
      <input
        class="value"
        value={row.value ?? ''}
        data-committed={row.value ?? ''}
        aria-label={valueLabel}
        spellcheck="false"
        autocomplete="off"
        onchange={(e) => setValue(index, e.currentTarget)}
        onkeydown={(e) => onEnter(e, (input) => setValue(index, input))}
      />
      <span class="tools">
        <button type="button" class="tool" disabled={index === 0} aria-label={t('form.row.up', { name: rowName(row, index) })} title={t('form.row.up', { name: rowName(row, index) })} onclick={() => onMove(index, index - 1)}>
          <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="m6 15 6-6 6 6" /></svg>
        </button>
        <button type="button" class="tool" disabled={index === rows.length - 1} aria-label={t('form.row.down', { name: rowName(row, index) })} title={t('form.row.down', { name: rowName(row, index) })} onclick={() => onMove(index, index + 1)}>
          <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="m6 9 6 6 6-6" /></svg>
        </button>
        <button type="button" class="tool" aria-label={t('form.row.remove', { name: rowName(row, index) })} title={t('form.row.remove', { name: rowName(row, index) })} onclick={() => onRemove(index)}>
          <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
        </button>
      </span>
    </li>
  {/each}
  {#if draft}
    <li class="row draft" bind:this={draftRow} onfocusout={onDraftFocusOut}>
      <input class="name" aria-label={nameLabel} spellcheck="false" autocomplete="off" onkeydown={(e) => onEnter(e, () => void commitDraft())} />
      <span class="separator" aria-hidden="true">{kind === 'query' ? '=' : ':'}</span>
      <input class="value" aria-label={valueLabel} spellcheck="false" autocomplete="off" onkeydown={(e) => onEnter(e, () => void commitDraft())} />
      <span class="tools"></span>
    </li>
  {/if}
</ul>
{#if !draft}
  <button type="button" class="add" bind:this={addButton} onclick={() => void openDraft()}>
    <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><path d="M12 5v14M5 12h14" /></svg>
    {t('form.add.row')} <span class="visually-hidden">{kind === 'query' ? t('form.add.query') : t('form.add.header')}</span>
  </button>
{/if}

<style>
  .rows {
    display: flex;
    flex-direction: column;
    gap: 4px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .row {
    display: grid;
    grid-template-columns: minmax(80px, 2fr) auto minmax(80px, 3fr) auto;
    align-items: center;
    gap: 6px;
  }

  input {
    min-width: 0;
    height: var(--control-height);
    padding: 0 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--content);
    color: var(--ink);
    font-family: var(--font-code);
    font-size: var(--text-code);
  }

  .separator {
    color: var(--muted);
    font-family: var(--font-code);
  }

  .tools {
    display: flex;
    gap: 2px;
    min-width: 84px;
  }

  .tool,
  .add {
    display: inline-flex;
    align-items: center;
    justify-content: center;
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    color: var(--text);
  }

  .tool {
    width: 28px;
    height: 28px;
  }

  .tool:disabled {
    color: var(--muted);
    opacity: 0.5;
  }

  .tool:not(:disabled):hover,
  .add:hover {
    background: var(--selection);
  }

  .add {
    align-self: flex-start;
    gap: 6px;
    height: 28px;
    margin-top: 4px;
    padding: 0 8px;
    color: var(--action);
    font-size: var(--text-m);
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
