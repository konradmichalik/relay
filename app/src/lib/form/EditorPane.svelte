<script lang="ts">
  // The editor column with its Text/Form toggle (⌥⌘F, concept §5.2 and §6.3). The text editor
  // stays mounted in form view: form edits go through it, so the dirty dot, the outline and ⌘Z
  // behave as if the change had been typed. Read-only files keep the text view (§6.7).
  import { onMount, tick } from 'svelte';
  import { registerCommand } from '../commands';
  import Editor from '../editor/Editor.svelte';
  import { t } from '../i18n';
  import type { RequestEdit, RequestForm } from '../ipc/form-contract';
  import { errorMessage } from '../state/errors';
  import type { EditorProps } from '../views';
  import { formRequest, isUndoKey, undoGoesToHistory } from './form';
  import RequestFormView from './RequestFormView.svelte';

  interface Props extends EditorProps {
    view: 'text' | 'form';
    onView: (view: 'text' | 'form') => void;
    /** `RequestOutline.index` under the editor cursor. */
    activeRequest: number | null;
    loadForm: (text: string, index: number) => Promise<RequestForm | null>;
    /** The whole text after `edit`; rejects with the core's `edit.*` error. */
    editRequest: (text: string, index: number, edit: RequestEdit) => Promise<string>;
  }

  let { view, onView, activeRequest, loadForm, editRequest, ...editorProps }: Props = $props();

  let editor: Editor | undefined = $state();
  let form: RequestForm | null = $state(null);
  let loadSeq = 0;

  const requests = $derived(editorProps.outline?.requests ?? []);
  const index = $derived(formRequest(requests, activeRequest));
  const shown = $derived(editorProps.readOnly ? 'text' : view);

  // The form follows the text, so typing, undo and external reloads show up in it.
  $effect(() => {
    const [text, at] = [editorProps.text, index];
    if (shown !== 'form' || at === null) {
      form = null;
      return;
    }
    const seq = ++loadSeq;
    void loadForm(text, at).then((loaded) => {
      if (seq === loadSeq) form = loaded;
    });
  });

  // The core answers with the whole text, so edits run one at a time, each against the editor's
  // latest text; an answer to text that changed meanwhile (typing) is dropped and asked again.
  let queue: Promise<unknown> = Promise.resolve();
  const ATTEMPTS = 3;

  function edit(change: RequestEdit): Promise<string | null> {
    const at = index;
    const run = queue.then(() => editNow(change, at));
    queue = run;
    return run;
  }

  async function editNow(change: RequestEdit, at: number | null): Promise<string | null> {
    try {
      for (let attempt = 0; attempt < ATTEMPTS; attempt++) {
        if (at === null || !editor) return null;
        const base = editor.currentText();
        const next = await editRequest(base, at, change);
        if (editor.currentText() === base) {
          editor.applyEdit(next);
          return null;
        }
      }
      return t('form.stale');
    } catch (error) {
      return errorMessage(error);
    }
  }

  async function show(next: 'text' | 'form', line?: number): Promise<void> {
    if (next === 'form' && editorProps.readOnly) return;
    onView(next);
    if (next !== 'text') return;
    await tick();
    const target = line ?? requests.find((request) => request.index === index)?.line;
    if (target !== undefined) editor?.revealLine(target);
  }

  function onFormKey(event: KeyboardEvent): void {
    const action = isUndoKey(event);
    if (!action || !undoGoesToHistory(event.target)) return;
    event.preventDefault();
    if (action === 'undo') editor?.undoEdit();
    else editor?.redoEdit();
  }

  onMount(() => registerCommand('view.toggleForm', () => void show(shown === 'form' ? 'text' : 'form')));
</script>

<div class="pane">
  <div class="bar">
    <div class="toggle" role="group" aria-label={t('form.toggle.label')} title={t('form.toggle.hint')}>
      <button type="button" aria-pressed={shown === 'text'} onclick={() => void show('text')}>{t('form.toggle.text')}</button>
      <button
        type="button"
        aria-pressed={shown === 'form'}
        aria-disabled={editorProps.readOnly}
        aria-describedby={editorProps.readOnly ? 'form-read-only' : undefined}
        onclick={() => void show('form')}
      >
        {#if editorProps.readOnly}
          <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true"><rect x="5" y="11" width="14" height="10" rx="2" /><path d="M8 11V7a4 4 0 0 1 8 0v4" /></svg>
        {/if}
        {t('form.toggle.form')}
      </button>
    </div>
    {#if editorProps.readOnly}
      <span id="form-read-only" class="visually-hidden">{t('form.fileReadOnly')}</span>
    {/if}
  </div>

  <div class="text" class:hidden={shown === 'form'}>
    <Editor bind:this={editor} {...editorProps} />
  </div>

  {#if shown === 'form'}
    <!-- ⌘Z in the form undoes the last form edit unless a field holds text not written yet. -->
    <!-- svelte-ignore a11y_no_static_element_interactions -->
    <div class="form" onkeydown={onFormKey}>
      {#if requests.length === 0}
        <p class="message">{t('form.empty')}</p>
      {:else if form && !form.editable}
        <p class="message">{t('form.invalid')}</p>
        <button type="button" class="link" onclick={() => void show('text')}>{t('form.editInText')}</button>
      {:else if form}
        <RequestFormView
          {form}
          {requests}
          onSelectRequest={(at) => editor?.selectRequest(at)}
          onEdit={edit}
          onEditInText={(line) => void show('text', line)}
        />
      {/if}
    </div>
  {/if}
</div>

<style>
  .pane {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
  }

  .bar {
    flex: 0 0 32px;
    display: flex;
    align-items: center;
    justify-content: flex-end;
    padding: 0 8px;
    border-bottom: 1px solid var(--line);
    background: var(--content);
  }

  .toggle {
    display: flex;
    padding: 2px;
    border-radius: var(--radius-m);
    background: var(--surface);
  }

  .toggle button {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    height: 22px;
    padding: 0 10px;
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    color: var(--text);
    font-size: var(--text-s);
  }

  .toggle button[aria-pressed='true'] {
    background: var(--raised);
    color: var(--ink);
    font-weight: 600;
    box-shadow: 0 0 0 1px var(--line);
  }

  .toggle button[aria-disabled='true'] {
    color: var(--muted);
  }

  .text {
    flex: 1;
    display: flex;
    flex-direction: column;
    min-height: 0;
  }

  .text.hidden {
    display: none;
  }

  .form {
    flex: 1;
    min-height: 0;
    overflow: auto;
    background: var(--content);
  }

  .message {
    margin: 16px 20px 8px;
    color: var(--text);
  }

  .link {
    margin: 0 20px;
    padding: 0;
    border: 0;
    background: none;
    color: var(--action);
    text-decoration: underline;
    text-underline-offset: 2px;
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
