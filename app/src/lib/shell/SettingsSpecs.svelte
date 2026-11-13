<script lang="ts">
  // Settings › Workspace › API specs (concept §7.2): the specs found in the folder, remote specs by
  // URL (fetched only on Load and Reload, cached in app data with their date) and "Ask the server".
  import { tick } from 'svelte';
  import { locale, t } from '../i18n';
  import type { SpecSummary } from '../ipc/spec-contract';
  import type { SpecStore } from '../state/spec.svelte';

  let { specs, askServer = null }: { specs: SpecStore; askServer?: (() => Promise<void>) | null } = $props();

  let url = $state('');
  const overview = $derived(specs.overview);
  const list = $derived(overview?.specs ?? []);

  const VERSION_LABELS = { swagger2: 'Swagger 2.0', openApi30: 'OpenAPI 3.0', openApi31: 'OpenAPI 3.1' } as const;

  function loadedAt(spec: SpecSummary): string | null {
    if (spec.source.kind !== 'remote' || spec.source.loadedAt === null) return null;
    return new Intl.DateTimeFormat(locale, { dateStyle: 'medium', timeStyle: 'short' }).format(spec.source.loadedAt);
  }

  function where(spec: SpecSummary): string {
    return spec.source.kind === 'file' ? spec.source.relative : spec.source.url;
  }

  function problemText(spec: SpecSummary): string {
    const problem = spec.problems[0];
    if (!problem) return t('spec.settings.invalid');
    const at = problem.line === null ? problem.file : `${problem.file}:${problem.line}`;
    return `${at} · ${problem.message}`;
  }

  let field: HTMLInputElement | undefined = $state();

  // Buttons stay focusable while a request runs (aria-disabled), so presses meanwhile are ignored here.
  async function add(event: SubmitEvent): Promise<void> {
    event.preventDefault();
    if (specs.busy || url.trim() === '') return;
    if (await specs.addRemote(url)) url = '';
  }

  function reload(remote: string): void {
    if (!specs.busy) void specs.reloadRemote(remote);
  }

  /** The spec's buttons go away with it, so focus moves to the URL field. */
  async function remove(remote: string): Promise<void> {
    if (specs.busy || !(await specs.removeRemote(remote))) return;
    await tick();
    field?.focus();
  }

  function ask(): void {
    if (!specs.busy) void askServer?.();
  }
</script>

<section class="group" aria-labelledby="specs-heading">
  <h4 id="specs-heading">{t('spec.settings.heading')}</h4>
  {#if overview === null || (overview.indexing && list.length === 0)}
    <p class="hint">{t('spec.settings.reading')}</p>
  {:else if list.length === 0}
    <p class="hint">{t('spec.settings.none')}</p>
  {:else}
    <ul class="specs">
      {#each list as spec (spec.id)}
        <li>
          <div class="title">
            <span class="square" class:invalid={spec.state === 'invalid'} aria-hidden="true"></span>
            <span class="name">{spec.title ?? where(spec)}</span>
            {#if spec.state === 'ready'}
              <span class="meta">
                {spec.version ? VERSION_LABELS[spec.version] : ''} · {t(spec.operationCount === 1 ? 'spec.settings.operation' : 'spec.settings.operations', { count: String(spec.operationCount) })}
              </span>
            {/if}
          </div>
          <code class="where selectable">{where(spec)}</code>
          {#if spec.state === 'invalid'}
            <p class="problem"><strong>{t('spec.settings.invalid')}</strong> {problemText(spec)}</p>
          {:else if spec.problems.length > 0}
            <p class="hint">{t(spec.problems.length === 1 ? 'spec.settings.warning' : 'spec.settings.warnings', { count: String(spec.problems.length) })}</p>
          {/if}
          {#if spec.source.kind === 'remote'}
            <div class="row">
              <p class="hint grow">{loadedAt(spec) ? t('spec.settings.loadedAt', { date: loadedAt(spec) ?? '' }) : ''}</p>
              <button type="button" aria-disabled={specs.busy} onclick={() => reload(where(spec))} aria-label={t('spec.settings.reloadLabel', { url: where(spec) })}
                >{t('spec.settings.reload')}</button
              >
              <button type="button" aria-disabled={specs.busy} onclick={() => void remove(where(spec))} aria-label={t('spec.settings.removeLabel', { url: where(spec) })}
                >{t('spec.settings.remove')}</button
              >
            </div>
          {/if}
        </li>
      {/each}
    </ul>
  {/if}

  <form class="group" onsubmit={add}>
    <label for="spec-url">{t('spec.settings.urlLabel')}</label>
    <div class="row">
      <input
        id="spec-url"
        class="selectable"
        type="url"
        inputmode="url"
        spellcheck="false"
        autocomplete="off"
        placeholder="https://api.example.com/openapi.json"
        bind:value={url}
        bind:this={field}
        aria-describedby="spec-url-hint"
      />
      <button type="submit" aria-disabled={specs.busy || url.trim() === ''}>{t('spec.settings.load')}</button>
    </div>
    <p id="spec-url-hint" class="hint">{t('spec.settings.urlHint')}</p>
  </form>

  {#if askServer}
    <div class="row">
      <button type="button" aria-disabled={specs.busy} onclick={ask} aria-describedby="ask-hint">{t('spec.settings.ask')}</button>
      <p id="ask-hint" class="hint grow">{t('spec.settings.askHint')}</p>
    </div>
  {/if}

  {#if specs.error}
    <p class="error" role="alert">{specs.error}</p>
  {:else if specs.notice}
    <p class="saved" role="status">{specs.notice}</p>
  {/if}
</section>

<style>
  .group {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  h4,
  label {
    margin: 0;
    color: var(--ink);
    font-size: var(--text-m);
    font-weight: 600;
  }

  .hint {
    margin: 0;
    color: var(--muted);
    font-size: var(--text-s);
  }

  .grow {
    flex: 1;
    min-width: 0;
  }

  .specs {
    display: flex;
    flex-direction: column;
    gap: 8px;
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .specs li {
    display: flex;
    flex-direction: column;
    gap: 2px;
    padding: 8px 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
  }

  .title {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .name {
    color: var(--ink);
    font-weight: 500;
  }

  .meta {
    color: var(--muted);
    font-size: var(--text-s);
  }

  .where {
    font-family: var(--font-code);
    font-size: var(--text-s);
    color: var(--text);
    overflow-wrap: anywhere;
  }

  .problem {
    margin: 0;
    font-size: var(--text-s);
    color: var(--text);
    overflow-wrap: anywhere;
  }

  .problem strong {
    color: var(--risk-text);
  }

  .square {
    flex: 0 0 auto;
    width: 8px;
    height: 8px;
    border-radius: 2px;
    background: var(--ok);
  }

  .square.invalid {
    background: var(--risk);
  }

  .row {
    display: flex;
    align-items: center;
    gap: 8px;
  }

  input {
    flex: 1;
    min-width: 0;
    height: var(--control-height);
    padding: 0 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
    font-family: var(--font-code);
    font-size: var(--text-m);
  }

  button {
    flex: 0 0 auto;
    height: var(--control-height);
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
    font-size: var(--text-m);
  }

  button[aria-disabled='true'] {
    opacity: 0.6;
  }

  .error,
  .saved {
    margin: 0;
    font-size: var(--text-m);
    overflow-wrap: anywhere;
  }

  .error {
    color: var(--risk-text);
  }

  .saved {
    color: var(--ok-text);
  }
</style>
