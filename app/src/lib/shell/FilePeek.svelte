<script lang="ts">
  // A handler or body file a request refers to (`> checks.js`, `< ./body.json`), for reading: the
  // editor opens only `.http` files, but what a send runs or sends must not stay out of sight.
  // Read-only on purpose; the file is edited where the rest of the project is. A native <dialog>
  // traps focus and closes on ⎋.
  import { t } from '../i18n';
  import Icon from '../icons/Icon.svelte';
  import CodeView from '../response/CodeView.svelte';
  import type { PeekedFile } from '../state/app.svelte';
  import { closeModal, openModal } from '../ui/dialog';

  let { file, onClose }: { file: PeekedFile | null; onClose: () => void } = $props();

  let dialog: HTMLDialogElement | undefined = $state();

  $effect(() => {
    if (!dialog) {
      return;
    }
    if (file && !dialog.open) {
      openModal(dialog);
    } else if (!file && dialog.open) {
      closeModal(dialog);
    }
  });
</script>

<dialog bind:this={dialog} class="sheet" aria-labelledby="peek-title" aria-describedby="peek-hint" onclose={onClose}>
  {#if file}
    <header>
      <h2 id="peek-title" class="selectable">{file.name}</h2>
      <button type="button" class="close" aria-label={t('editor.file.close')} onclick={onClose}>
        <Icon name="x" size={10} stroke={2.5} />
      </button>
    </header>
    <p id="peek-hint" class="hint">
      {t('editor.file.readOnly')}{#if file.truncated}{' '}{t('editor.file.truncated')}{/if}
    </p>
    <div class="text">
      {#key file}
        <CodeView text={file.text} language={file.name.endsWith('.json') ? 'json' : 'plain'} numbered line={file.line} label={file.name} />
      {/key}
    </div>
  {/if}
</dialog>

<style>
  .sheet {
    width: min(820px, calc(100vw - 32px));
    height: min(640px, calc(100vh - 64px));
    padding: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--content);
    color: var(--text);
    box-shadow: 0 12px 32px rgb(20 23 28 / 22%);
  }

  .sheet[open] {
    display: flex;
    flex-direction: column;
  }

  .sheet::backdrop {
    background: rgb(20 23 28 / 25%);
  }

  header {
    display: flex;
    flex: none;
    align-items: center;
    height: var(--bar-height);
    padding: 0 8px 0 16px;
    border-bottom: 1px solid var(--line);
    background: var(--bar);
  }

  h2 {
    flex: 1;
    margin: 0;
    overflow: hidden;
    color: var(--ink);
    font: 600 var(--text-code) / 1.5 var(--font-code);
    text-overflow: ellipsis;
    white-space: nowrap;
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

  .hint {
    flex: none;
    margin: 0;
    padding: 8px 16px;
    border-bottom: 1px solid var(--line);
    color: var(--muted);
    font-size: var(--text-s);
  }

  .text {
    flex: 1;
    min-height: 0;
    overflow: auto;
  }
</style>
