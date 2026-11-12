<script lang="ts">
  // Empty folder (concept §6.7, States board): explain the search rules and offer a next step.
  import { t } from '../i18n';
  import type { CreateOutcome } from '../state/app.svelte';

  let {
    onCreate,
    onCurl,
    onOpenExample,
  }: {
    onCreate: (name: string) => Promise<CreateOutcome>;
    onCurl: (command: string, name: string) => Promise<CreateOutcome>;
    /** Opens the bundled example folder instead of this one. */
    onOpenExample: () => void;
  } = $props();

  let mode = $state<'idle' | 'new' | 'curl'>('idle');
  let name = $state('requests.http');
  let command = $state('');
  let error = $state<string | null>(null);
  let busy = $state(false);

  function start(next: typeof mode): void {
    mode = next;
    error = null;
  }

  async function submit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    busy = true;
    error = mode === 'curl' ? await onCurl(command, name) : await onCreate(name);
    busy = false;
  }

  /** Moves focus into the form that just opened. */
  function focusOnMount(node: HTMLElement, enabled = true): void {
    if (enabled) {
      node.focus();
    }
  }
</script>

<section class="empty" aria-labelledby="empty-title">
  <h2 id="empty-title">{t('workspace.empty.title')}</h2>
  <p class="hint">{t('workspace.empty.hint')}</p>

  {#if mode === 'idle'}
    <div class="actions" role="group" aria-label={t('create.label')}>
      <button type="button" class="primary" onclick={() => start('new')}>{t('create.newFile')}</button>
      <button type="button" onclick={() => start('curl')}>{t('create.pasteCurl')}</button>
      <button type="button" onclick={onOpenExample}>{t('create.example')}</button>
    </div>
  {:else}
    <form onsubmit={submit}>
      {#if mode === 'curl'}
        <label for="curl-command">{t('create.curl.label')}</label>
        <textarea id="curl-command" class="selectable" rows="4" spellcheck="false" bind:value={command} use:focusOnMount></textarea>
      {/if}
      <label for="new-file-name">{t('create.name')}</label>
      <input
        id="new-file-name"
        class="selectable"
        type="text"
        spellcheck="false"
        autocomplete="off"
        bind:value={name}
        aria-invalid={error !== null}
        aria-describedby={error ? 'create-error' : undefined}
        use:focusOnMount={mode === 'new'}
      />
      {#if error}
        <p id="create-error" class="error" role="alert">{error}</p>
      {/if}
      <div class="actions">
        <button type="submit" class="primary" disabled={busy}>{mode === 'curl' ? t('create.curl.convert') : t('create.create')}</button>
        <button type="button" onclick={() => start('idle')}>{t('create.cancel')}</button>
      </div>
    </form>
  {/if}
</section>

<style>
  .empty {
    flex: 1;
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    gap: 8px;
    padding: 24px;
    text-align: center;
  }

  h2 {
    margin: 0;
    color: var(--ink);
    font-size: var(--text-l);
    font-weight: 500;
  }

  .hint {
    max-width: 340px;
    margin: 0;
    color: var(--muted);
    font-size: var(--text-m);
  }

  form {
    display: flex;
    flex-direction: column;
    gap: 6px;
    width: min(420px, 100%);
    margin-top: 8px;
    text-align: left;
  }

  label {
    color: var(--ink);
    font-size: var(--text-m);
    font-weight: 600;
  }

  input,
  textarea {
    padding: 4px 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
    font-family: var(--font-code);
    font-size: var(--text-m);
  }

  input {
    height: var(--control-height);
  }

  textarea {
    resize: vertical;
  }

  [aria-invalid='true'] {
    border-color: var(--risk);
  }

  .error {
    margin: 0;
    color: var(--risk-text);
    font-size: var(--text-m);
  }

  .actions {
    display: flex;
    justify-content: center;
    gap: 8px;
    margin-top: 8px;
  }

  form .actions {
    justify-content: flex-start;
  }

  button {
    height: var(--control-height);
    padding: 0 12px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
    font-size: var(--text-m);
  }

  button.primary {
    border-color: var(--action);
    background: var(--action);
    color: var(--on-action);
    font-weight: 600;
  }

  button:disabled {
    opacity: 0.6;
  }
</style>
