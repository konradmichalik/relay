<script lang="ts">
  // The form of one request (concept §5.2 and the "Main view form" board): sections instead of tabs,
  // shown only when the request uses them (§6.8). Every field writes through the core edit API,
  // so the text, the dirty dot and undo follow; parts the form cannot edit stay read-only.
  import { tick } from 'svelte';
  import { t, type MessageKey } from '../i18n';
  import type { RequestOutline } from '../ipc/contract';
  import type { ReadOnlyPart, RequestEdit, RequestForm } from '../ipc/form-contract';
  import FormRows from './FormRows.svelte';
  import { methodChoices, SECTIONS, visibleSections, type Section } from './form';
  import Icon from '../icons/Icon.svelte';

  interface Props {
    form: RequestForm;
    requests: RequestOutline[];
    onSelectRequest: (index: number) => void;
    /** Resolves with the error message, or `null` once the edit is in the text. */
    onEdit: (edit: RequestEdit) => Promise<string | null>;
    onEditInText: (line: number) => void;
    /** Sends the request shown; the text editor behind the form is hidden, so its chip is out of reach. */
    onSend: () => void;
  }

  let { form, requests, onSelectRequest, onEdit, onEditInText, onSend }: Props = $props();

  let added = $state<ReadonlySet<Section>>(new Set());
  let drafts = $state({ query: false, headers: false });
  let error = $state<string | null>(null);
  /** The edit the error belongs to, so its field can point at the message. */
  let refused = $state<RequestEdit['kind'] | null>(null);
  let root: HTMLElement | undefined = $state();

  // Another request starts without the drafts and the error of the previous one.
  let shownPosition = 0;
  $effect(() => {
    if (form.position === shownPosition) return;
    shownPosition = form.position;
    added = new Set();
    drafts = { query: false, headers: false };
    error = null;
  });

  const sections = $derived(visibleSections(form, added));
  const missing = $derived(SECTIONS.filter((section) => !sections.includes(section)));
  const SECTION_LABEL: Record<Section, MessageKey> = { query: 'form.query', headers: 'form.headers', body: 'form.body' };
  const ADD_LABEL: Record<Section, MessageKey> = { query: 'form.add.query', headers: 'form.add.header', body: 'form.add.body' };
  const PART_LABEL: Record<ReadOnlyPart['kind'], MessageKey> = {
    preRequestHandler: 'form.readOnly.preRequestHandler',
    responseHandler: 'form.readOnly.responseHandler',
    responseRedirect: 'form.readOnly.responseRedirect',
  };

  async function write(edit: RequestEdit): Promise<boolean> {
    error = await onEdit(edit);
    refused = error === null ? null : edit.kind;
    return error === null;
  }

  const invalid = (kind: RequestEdit['kind']) => error !== null && refused === kind;
  const describedBy = (kind: RequestEdit['kind']) => (invalid(kind) ? 'form-error' : undefined);

  function changed(target: HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement): boolean {
    return target.value !== target.dataset.committed;
  }

  function onEnter(event: KeyboardEvent, commit: (input: HTMLInputElement) => void): void {
    if (event.key !== 'Enter' || event.isComposing) return;
    event.preventDefault();
    commit(event.currentTarget as HTMLInputElement);
  }

  function setName(input: HTMLInputElement): void {
    if (changed(input)) void write({ kind: 'setName', name: input.value });
  }

  function setUrl(input: HTMLInputElement): void {
    if (changed(input)) void write({ kind: 'setUrl', url: input.value });
  }

  function setBody(area: HTMLTextAreaElement): void {
    if (!changed(area)) return;
    void write({ kind: 'setBody', text: area.value }).then((written) => {
      if (written) added = new Set([...added].filter((section) => section !== 'body'));
    });
  }

  async function addSection(section: Section): Promise<void> {
    added = new Set([...added, section]);
    if (section !== 'body') drafts = { ...drafts, [section]: true };
    await tick();
    root?.querySelector<HTMLElement>(`[data-section="${section}"] :is(input, textarea)`)?.focus();
  }

  function closeDraft(section: 'query' | 'headers', open: boolean): void {
    drafts = { ...drafts, [section]: open };
    if (!open) added = new Set([...added].filter((s) => s !== section));
  }

  const requestLabel = (request: RequestOutline) => `${request.method} ${request.name ?? request.url}`;
</script>

<form class="request-form" aria-label={t('form.label')} bind:this={root} onsubmit={(e) => e.preventDefault()}>
  {#if requests.length > 1}
    <label class="picker">
      <span class="label">{t('form.request')}</span>
      <select value={String(form.position)} onchange={(e) => onSelectRequest(Number(e.currentTarget.value))}>
        {#each requests as request (request.index)}
          <option value={String(request.index)}>{requestLabel(request)}</option>
        {/each}
      </select>
    </label>
  {/if}

  <div class="field">
    <label class="label" for="form-name">{t('form.name')}</label>
    <input
      id="form-name"
      class="text"
      value={form.name ?? ''}
      data-committed={form.name ?? ''}
      placeholder={t('form.name.placeholder')}
      spellcheck="false"
      autocomplete="off"
      aria-invalid={invalid('setName')}
      aria-describedby={describedBy('setName')}
      onchange={(e) => setName(e.currentTarget)}
      onkeydown={(e) => onEnter(e, setName)}
    />
  </div>

  <div class="request-line">
    <div class="field method">
      <label class="label" for="form-method">{t('form.method')}</label>
      <select
        id="form-method"
        value={form.method}
        data-method={form.method.toLowerCase()}
        aria-invalid={invalid('setMethod')}
        aria-describedby={describedBy('setMethod')}
        onchange={(e) => void write({ kind: 'setMethod', method: e.currentTarget.value })}
      >
        {#each methodChoices(form.method) as method (method)}
          <option value={method}>{method}</option>
        {/each}
      </select>
    </div>
    <div class="field url">
      <label class="label" for="form-url">{t('form.url')}</label>
      <input
        id="form-url"
        class="text code"
        value={form.url}
        data-committed={form.url}
        spellcheck="false"
        autocomplete="off"
        aria-invalid={invalid('setUrl')}
        aria-describedby={describedBy('setUrl')}
        onchange={(e) => setUrl(e.currentTarget)}
        onkeydown={(e) => onEnter(e, setUrl)}
      />
    </div>
    <button type="button" class="send" aria-label={t('editor.send.label')} onclick={onSend}>
      <Icon name="player-play" size={13} />{t('editor.send')}<kbd>⌘↵</kbd>
    </button>
  </div>

  {#if error}
    <p id="form-error" class="error" role="alert">{t('form.failed')}: {error}</p>
  {/if}

  {#each sections as section (section)}
    <section class="section" data-section={section} aria-labelledby={`form-section-${section}`}>
      <h2 id={`form-section-${section}`}>{t(SECTION_LABEL[section])}</h2>
      {#if section === 'query'}
        <FormRows
          kind="query"
          rows={form.query}
          draft={drafts.query}
          onDraft={(open) => closeDraft('query', open)}
          onSet={(index, name, value) => void write({ kind: 'setQueryParam', index, name, value })}
          onAdd={(name, value) => write({ kind: 'addQueryParam', name, value })}
          onRemove={(index) => write({ kind: 'removeQueryParam', index })}
          onMove={(from, to) => write({ kind: 'moveQueryParam', from, to })}
        />
      {:else if section === 'headers'}
        <FormRows
          kind="header"
          rows={form.headers}
          draft={drafts.headers}
          onDraft={(open) => closeDraft('headers', open)}
          onSet={(index, name, value) => void write({ kind: 'setHeader', index, name, value: value ?? '' })}
          onAdd={(name, value) => write({ kind: 'addHeader', name, value: value ?? '' })}
          onRemove={(index) => write({ kind: 'removeHeader', index })}
          onMove={(from, to) => write({ kind: 'moveHeader', from, to })}
        />
      {:else if form.body.kind === 'readOnly'}
        <p class="note">{t('form.readOnly.body')}</p>
        <pre class="read-only">{form.body.text}</pre>
        <button type="button" class="link" onclick={() => form.body.kind === 'readOnly' && onEditInText(form.body.line)}>{t('form.editInText')}</button>
      {:else}
        <textarea
          class="body"
          aria-labelledby={`form-section-${section}`}
          value={form.body.kind === 'text' ? form.body.text : ''}
          data-committed={form.body.kind === 'text' ? form.body.text : ''}
          spellcheck="false"
          rows="8"
          aria-invalid={invalid('setBody')}
          aria-describedby={describedBy('setBody')}
          onchange={(e) => setBody(e.currentTarget)}
          onblur={(e) => {
            if (e.currentTarget.value === '' && form.body.kind === 'none') added = new Set([...added].filter((s) => s !== 'body'));
          }}
        ></textarea>
      {/if}
    </section>
  {/each}

  {#each form.readOnly as part (part.line)}
    <section class="section" aria-labelledby={`form-part-${part.line}`}>
      <h2 id={`form-part-${part.line}`}>{t(PART_LABEL[part.kind])}</h2>
      <pre class="read-only">{part.text}</pre>
      <button type="button" class="link" onclick={() => onEditInText(part.line)}>{t('form.editInText')}</button>
    </section>
  {/each}

  {#if missing.length > 0}
    <div class="add-sections" role="group" aria-label={t('form.add.label')}>
      <span class="label" aria-hidden="true">{t('form.add.label')}</span>
      {#each missing as section (section)}
        <button type="button" class="chip" onclick={() => void addSection(section)}>
          <Icon name="plus" size={12} />
          {t(ADD_LABEL[section])}
        </button>
      {/each}
    </div>
  {/if}
</form>

<style>
  .request-form {
    display: flex;
    flex-direction: column;
    gap: 14px;
    max-width: 880px;
    padding: 16px 20px 24px;
  }

  .field {
    display: flex;
    flex-direction: column;
    gap: 4px;
    min-width: 0;
  }

  .label,
  h2 {
    margin: 0;
    color: var(--ink);
    font-size: var(--text-m);
    font-weight: 600;
  }

  .picker {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  .request-line {
    display: flex;
    gap: 8px;
  }

  .method {
    flex: 0 0 auto;
  }

  .url {
    flex: 1 1 auto;
  }

  /* The label above the fields takes a line, so the button lines up with the inputs at the bottom. */
  .send {
    flex: 0 0 auto;
    align-self: flex-end;
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: var(--control-height);
    padding: 0 10px;
    border: 0;
    border-radius: var(--radius-m);
    background: var(--action);
    color: var(--on-action);
    font-size: var(--text-m);
    font-weight: 600;
    white-space: nowrap;
  }

  .send kbd {
    font-family: inherit;
    font-size: var(--text-s);
    font-weight: 500;
    opacity: 0.85;
  }

  input.text,
  select,
  textarea {
    min-width: 0;
    border: 1px solid var(--line);
    border-radius: var(--radius-s);
    background: var(--content);
    color: var(--ink);
  }

  input.text,
  select {
    height: var(--control-height);
    padding: 0 8px;
  }

  select {
    font-weight: 600;
  }

  .code,
  textarea,
  pre {
    font-family: var(--font-code);
    font-size: var(--text-code);
  }

  .section {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
  }

  textarea {
    padding: 8px;
    resize: vertical;
    line-height: 1.5;
  }

  .read-only {
    margin: 0;
    padding: 8px;
    overflow: auto;
    border-radius: var(--radius-s);
    background: var(--surface);
    color: var(--text);
    white-space: pre-wrap;
    user-select: text;
    -webkit-user-select: text;
  }

  .note {
    margin: 0;
    color: var(--muted);
    font-size: var(--text-s);
  }

  .link {
    align-self: flex-start;
    padding: 0;
    border: 0;
    background: none;
    color: var(--action);
    font-size: var(--text-m);
    text-decoration: underline;
    text-underline-offset: 2px;
  }

  .error {
    margin: 0;
    color: var(--risk-text);
    font-size: var(--text-m);
  }

  .add-sections {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px;
    padding-top: 12px;
    border-top: 1px solid var(--line);
  }

  .add-sections .label {
    color: var(--muted);
    font-weight: 400;
  }

  .chip {
    display: inline-flex;
    align-items: center;
    gap: 6px;
    height: 28px;
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--raised);
    color: var(--ink);
    font-size: var(--text-m);
  }

  .chip:hover {
    background: var(--selection);
  }
</style>
