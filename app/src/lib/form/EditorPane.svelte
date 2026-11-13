<script lang="ts">
  // The editor column with the text editor and the form (⌥⌘F, concept §5.2 and §6.3; the switch
  // itself is `ViewToggle` in the tab bar). The text editor stays mounted in form view: form edits
  // go through it, so the dirty dot, the outline and ⌘Z behave as if the change had been typed.
  // Read-only files keep the text view (§6.7).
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

  // A switch back to the text, from the tab bar or from the form, puts the cursor on the request
  // that was shown; "Edit in text" names the exact line instead.
  let pendingLine: number | undefined;
  let previous: 'text' | 'form' | null = null;

  $effect(() => {
    const now = shown;
    if (previous === null || previous === now) {
      previous = now;
      return;
    }
    previous = now;
    if (now !== 'text') return;
    const line = pendingLine;
    pendingLine = undefined;
    void tick().then(() => {
      const target = line ?? requests.find((request) => request.index === index)?.line;
      if (target !== undefined) editor?.revealLine(target);
    });
  });

  function show(next: 'text' | 'form', line?: number): void {
    if (next === 'form' && editorProps.readOnly) return;
    pendingLine = line;
    onView(next);
  }

  // After the edits still in flight: a field that was just left has written its value by then.
  function send(): void {
    const at = index;
    void queue.then(() => {
      if (at !== null) editorProps.onSend(at);
    });
  }

  function onFormKey(event: KeyboardEvent): void {
    // The editor's own ⌘↵ binding is out of reach while the form shows; in Tauri the menu repeats it.
    if (event.key === 'Enter' && (event.metaKey || event.ctrlKey)) {
      event.preventDefault();
      // A field writes its value on `change`, which a textarea only fires when it loses focus.
      if (event.target instanceof HTMLElement) {
        event.target.blur();
        event.target.focus();
      }
      send();
      return;
    }
    const action = isUndoKey(event);
    if (!action || !undoGoesToHistory(event.target)) return;
    event.preventDefault();
    if (action === 'undo') editor?.undoEdit();
    else editor?.redoEdit();
  }

  onMount(() => registerCommand('view.toggleForm', () => show(shown === 'form' ? 'text' : 'form')));
</script>

<div class="pane">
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
        <button type="button" class="link" onclick={() => show('text')}>{t('form.editInText')}</button>
      {:else if form}
        <RequestFormView
          {form}
          {requests}
          onSelectRequest={(at) => editor?.selectRequest(at)}
          onEdit={edit}
          onEditInText={(line) => show('text', line)}
          onSend={send}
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

</style>
