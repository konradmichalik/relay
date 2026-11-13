<script lang="ts">
  // One name of the variables screen: value (masked until revealed), the deciding source with a
  // way to its definition, and the sources it overrides. A missing name offers to save a value.
  import { tick } from 'svelte';
  import { t } from '../i18n';
  import type { VariableEntry, VariableSource } from '../ipc/contract';
  import { canSave, definitionOf, isMissing } from '../state/variables';
  import { tooltip } from '../ui/tooltip';

  let {
    entry,
    environment,
    hasFile,
    revealed,
    onReveal,
    onHide,
    onOpen,
    onCopy,
    onSave,
  }: {
    entry: VariableEntry;
    environment: string | null;
    /** A `.http` file is active, so a missing value can be saved for it. */
    hasFile: boolean;
    /** The unmasked value, only after the user asked for it. */
    revealed: string | undefined;
    onReveal: () => void;
    onHide: () => void;
    onOpen: (file: string, line: number) => void;
    onCopy: (location: string) => void;
    onSave: (value: string) => Promise<boolean>;
  } = $props();

  const missing = $derived(isMissing(entry));
  const definition = $derived(definitionOf(entry.source));
  let draft = $state('');
  let saving = $state(false);

  const kindLabel = (source: VariableSource): string => t(`editor.variable.kind.${source.kind}`);
  const where = (source: VariableSource): string | null => {
    const found = definitionOf(source);
    return found === null ? null : found.kind === 'open' ? `${found.file}:${found.line}` : found.text;
  };

  let header: HTMLElement | undefined = $state();

  async function save(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (draft === '' || saving) return;
    saving = true;
    const saved = await onSave(draft);
    saving = false;
    if (!saved) return;
    draft = '';
    // The form goes away with the missing value; the row's name keeps the place.
    await tick();
    if (!missing) header?.focus();
  }
</script>

<tr class:missing>
  <th scope="row" class="name" tabindex="-1" bind:this={header}>
    <code class="selectable">{entry.name}</code>
    {#if missing}
      <span class="flag"><span aria-hidden="true">!</span> {t('editor.variable.missing')}</span>
    {:else if entry.used}
      <span class="used" use:tooltip={t('variables.used')}><span aria-hidden="true">●</span><span class="visually-hidden">{t('variables.used')}</span></span>
    {/if}
  </th>
  <td class="value">
    <div class="value-line">
    {#if missing}
      {#if !hasFile}
        <span class="muted">{t('variables.save.noFile')}</span>
      {:else if !canSave(entry, environment)}
        <span class="muted">{t('missing.save.noEnvironment')}</span>
      {:else}
        <form class="save" onsubmit={save} aria-busy={saving}>
          <label class="visually-hidden" for="variable-save-{entry.name}">{t('variables.save.value', { name: entry.name })}</label>
          <input id="variable-save-{entry.name}" type="password" autocomplete="off" spellcheck="false" bind:value={draft} />
          <button type="submit" aria-disabled={saving || draft === ''}>{t('missing.save')}</button>
        </form>
      {/if}
    {:else if entry.blockedByTrust}
      <span class="muted">{t('editor.variable.blocked')}</span>
    {:else if entry.value === null}
      <span class="muted">{t('editor.variable.atSend')}</span>
    {:else if entry.masked}
      <!-- One toggle, so focus stays on it when the value shows or hides. -->
      {#if revealed !== undefined}
        <code class="selectable revealed">{revealed}</code>
      {:else}
        <code use:tooltip={t('editor.variable.masked')}>{entry.value}</code>
        <span class="visually-hidden">{t('editor.variable.masked')}</span>
      {/if}
      <button
        type="button"
        class="inline"
        aria-pressed={revealed !== undefined}
        aria-label={t('variables.reveal.label', { name: entry.name })}
        onclick={revealed !== undefined ? onHide : onReveal}>{t('variables.reveal')}</button
      >
    {:else}
      <code class="selectable">{entry.value}</code>
    {/if}
    </div>
    <div class="source">
    {#if entry.source}
      <span class="kind">{kindLabel(entry.source)}</span>
      {#if definition?.kind === 'open'}
        <button
          type="button"
          class="link"
          aria-label={t('variables.open.label', { file: definition.file, line: String(definition.line) })}
          onclick={() => onOpen(definition.file, definition.line)}>{definition.file}:{definition.line}</button
        >
      {:else if definition?.kind === 'location'}
        <code class="selectable location">{definition.text}</code>
        <button type="button" class="inline" aria-label={t('variables.copy.label', { location: definition.text })} onclick={() => onCopy(definition.text)}>
          <span aria-hidden="true">⧉</span>
        </button>
      {/if}
      {#if entry.overrides.length > 0}
        <div class="overrides">
          <span class="muted">{t('variables.column.overrides')}:</span>
          <ul>
            {#each entry.overrides as source, i (i)}
              <li><s>{kindLabel(source)}{#if where(source)}&nbsp;<code>{where(source)}</code>{/if}</s></li>
            {/each}
          </ul>
        </div>
      {/if}
    {:else}
      <span class="muted">{t('editor.variable.missingHint')}</span>
    {/if}
    </div>
  </td>
</tr>

<style>
  tr {
    border-bottom: 1px solid var(--line);
  }

  th,
  td {
    padding: 6px 8px;
    text-align: left;
    vertical-align: top;
    font-weight: normal;
  }

  .name {
    padding-left: 16px;
    white-space: nowrap;
  }

  code {
    font-family: var(--font-code);
    font-size: var(--text-m);
    color: var(--ink);
    overflow-wrap: anywhere;
  }

  .name code {
    color: var(--variable);
    overflow-wrap: normal;
  }

  .flag {
    display: block;
    color: var(--risk-text);
    font-size: var(--text-s);
    font-weight: 600;
  }

  .used {
    margin-left: 4px;
    color: var(--muted);
    font-size: var(--text-s);
  }

  .value {
    width: 100%;
  }

  /* The value as one block of text, so a URL breaks where it must and not in a 30 % column. */
  .value-line {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
  }

  /* Under the value, as small print: the kind of source, where it is defined, what it overrides. */
  .source {
    display: flex;
    flex-wrap: wrap;
    align-items: baseline;
    gap: 2px 6px;
    margin-top: 2px;
  }

  .source .overrides {
    flex-basis: 100%;
  }

  .muted {
    color: var(--muted);
    font-size: var(--text-s);
  }

  .kind {
    color: var(--text);
    font-size: var(--text-s);
  }

  .location {
    font-size: var(--text-s);
    color: var(--text);
  }

  .overrides {
    margin-top: 4px;
    font-size: var(--text-s);
  }

  .overrides ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .overrides li,
  .overrides code {
    color: var(--muted);
    font-size: var(--text-s);
  }

  button.inline,
  button.link {
    min-height: 24px;
    margin-left: 4px;
    padding: 0 6px;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--content);
    color: var(--ink);
    font-size: var(--text-s);
  }

  button.link {
    margin-left: 0;
    border: 0;
    padding: 0;
    background: transparent;
    color: var(--action);
    font-family: var(--font-code);
    text-decoration: underline;
  }

  .save {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
  }

  .save input {
    flex: 1 1 8em;
    min-width: 0;
    height: var(--control-height);
    padding: 0 6px;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--content);
    color: var(--ink);
    font-family: var(--font-code);
  }

  .save button {
    height: var(--control-height);
    padding: 0 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
    font-size: var(--text-s);
  }

  button.inline[aria-pressed='true'] {
    background: var(--selection);
  }

  .save button[aria-disabled='true'] {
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
