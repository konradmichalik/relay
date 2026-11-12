<script lang="ts">
  // File › Import (⌘⇧I, sidebar button): a cURL command becomes a request in a new `.http` file,
  // the same conversion as "Paste cURL" in an empty folder. A native <dialog> traps focus and
  // closes on ⎋.
  import { t } from '../i18n';
  import type { CreateOutcome } from '../state/app.svelte';

  let {
    open,
    onClose,
    onImport,
  }: {
    open: boolean;
    onClose: () => void;
    onImport: (command: string, name: string) => Promise<CreateOutcome>;
  } = $props();

  let dialog: HTMLDialogElement | undefined = $state();
  let command = $state('');
  let name = $state('imported.http');
  let error = $state<string | null>(null);
  let busy = $state(false);

  $effect(() => {
    if (!dialog) {
      return;
    }
    // jsdom has no showModal; the open attribute keeps the sheet testable there.
    if (open && !dialog.open) {
      error = null;
      if (typeof dialog.showModal === 'function') {
        dialog.showModal();
      } else {
        dialog.setAttribute('open', '');
      }
    } else if (!open && dialog.open) {
      dialog.close?.();
      dialog.removeAttribute('open');
    }
  });

  async function submit(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    busy = true;
    error = await onImport(command, name);
    busy = false;
    if (error === null) {
      command = '';
    }
  }
</script>

<dialog bind:this={dialog} class="sheet" aria-labelledby="import-title" aria-describedby="import-hint" onclose={onClose}>
  <header>
    <h2 id="import-title">{t('import.title')}</h2>
    <button type="button" class="close" aria-label={t('import.close')} onclick={onClose}>
      <svg width="10" height="10" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" aria-hidden="true"><path d="M6 6l12 12M18 6 6 18" /></svg>
    </button>
  </header>
  <form onsubmit={submit}>
    <p id="import-hint" class="hint">{t('import.hint')}</p>
    <label for="import-command">{t('create.curl.label')}</label>
    <!-- svelte-ignore a11y_autofocus -->
    <textarea id="import-command" class="selectable" rows="5" spellcheck="false" autofocus bind:value={command}></textarea>
    <label for="import-name">{t('create.name')}</label>
    <input
      id="import-name"
      class="selectable"
      type="text"
      spellcheck="false"
      autocomplete="off"
      bind:value={name}
      aria-invalid={error !== null}
      aria-describedby={error ? 'import-error' : undefined}
    />
    {#if error}
      <p id="import-error" class="error" role="alert">{error}</p>
    {/if}
    <div class="actions">
      <button type="submit" class="primary" disabled={busy}>{t('create.curl.convert')}</button>
      <button type="button" onclick={onClose}>{t('create.cancel')}</button>
    </div>
  </form>
</dialog>

<style>
  .sheet {
    width: min(520px, calc(100vw - 32px));
    max-height: calc(100vh - 64px);
    padding: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--content);
    color: var(--text);
    box-shadow: 0 12px 32px rgb(20 23 28 / 22%);
  }

  .sheet::backdrop {
    background: rgb(20 23 28 / 25%);
  }

  header {
    display: flex;
    align-items: center;
    height: var(--bar-height);
    padding: 0 8px 0 16px;
    border-bottom: 1px solid var(--line);
    background: var(--bar);
  }

  h2 {
    flex: 1;
    margin: 0;
    color: var(--ink);
    font-size: var(--text-l);
    font-weight: 600;
  }

  .close {
    display: flex;
    align-items: center;
    justify-content: center;
    width: var(--control-height);
    height: var(--control-height);
    border: 0;
    border-radius: var(--radius-m);
    background: transparent;
    color: var(--muted);
  }

  form {
    display: flex;
    flex-direction: column;
    gap: 6px;
    padding: 16px 20px 20px;
  }

  .hint {
    margin: 0 0 8px;
    color: var(--muted);
    font-size: var(--text-m);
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
    gap: 8px;
    margin-top: 8px;
  }

  button:not(.close) {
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
