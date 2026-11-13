<script lang="ts">
  // Missing variables (concept §6.7): enter each value, then send once with it or save it to the
  // private env file. Values live only in this form; a send replaces the refused state and drops them.
  import { t } from '../i18n';

  let {
    names,
    environment,
    onUseOnce,
    onSave,
  }: {
    names: string[];
    /** The selected environment; saving needs one. */
    environment: string | null;
    onUseOnce: (values: Record<string, string>) => void;
    onSave: (values: Record<string, string>) => Promise<void>;
  } = $props();

  /** A path into a structured value (`user.token`, `items[0]`): the resolver reads the root only, so a flat value for the whole path would not resolve. */
  const isPath = (name: string): boolean => /[.[]/.test(name);
  const plain = $derived(names.filter((name) => !isPath(name)));
  const paths = $derived(names.filter(isPath));

  const id = $props.id();
  let form: HTMLFormElement;
  let values = $state<Record<string, string>>({});
  let show = $state(false);
  let busy = $state(false);

  function entered(): Record<string, string> {
    return Object.fromEntries(plain.map((name) => [name, values[name] ?? '']));
  }

  function useOnce(event: SubmitEvent): void {
    event.preventDefault();
    onUseOnce(entered());
  }

  async function save(): Promise<void> {
    if (!form.reportValidity()) {
      return;
    }
    busy = true;
    try {
      await onSave(entered());
    } finally {
      busy = false;
    }
  }
</script>

<form class="missing rl-in" aria-label={t('missing.label')} aria-busy={busy} bind:this={form} onsubmit={useOnce}>
  {#if plain.length > 0}
    <p class="hint">{t('missing.hint')}</p>
  {/if}
  {#each plain as name, index (name)}
    <div class="field">
      <label for={`${id}-${index}`}><code>{name}</code></label>
      <input
        id={`${id}-${index}`}
        class="selectable"
        type={show ? 'text' : 'password'}
        required
        aria-required="true"
        autocomplete="off"
        spellcheck="false"
        bind:value={values[name]}
      />
    </div>
  {/each}
  {#if paths.length > 0}
    <ul class="paths">
      {#each paths as name (name)}
        <li><code>{name}</code> {t('missing.path')}</li>
      {/each}
    </ul>
  {/if}
  {#if plain.length > 0}
    <label class="toggle"><input type="checkbox" bind:checked={show} /> {t('missing.show')}</label>
    <div class="actions">
      <button type="submit" class="primary" disabled={busy}>{t('missing.useOnce')}</button>
      <button
        type="button"
        disabled={environment === null || busy}
        aria-describedby={environment === null ? `${id}-reason` : undefined}
        onclick={() => void save()}>{t('missing.save')}</button
      >
    </div>
    {#if environment === null}
      <p id={`${id}-reason`} class="reason">{t('missing.save.noEnvironment')}</p>
    {/if}
  {/if}
</form>

<style>
  .missing {
    display: flex;
    flex-direction: column;
    gap: 8px;
    padding: 12px 16px;
    border-bottom: 1px solid var(--line);
    font-size: var(--text-m);
    color: var(--text);
  }

  p {
    margin: 0;
    line-height: 18px;
  }

  .hint,
  .reason,
  .paths {
    color: var(--muted);
  }

  .paths {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .field {
    display: grid;
    grid-template-columns: minmax(80px, max-content) minmax(0, 1fr);
    align-items: center;
    gap: 8px;
  }

  code {
    color: var(--ink);
    font-family: var(--font-code);
    font-size: var(--text-m);
  }

  .field input {
    height: var(--control-height);
    padding: 0 8px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
    font-family: var(--font-code);
    font-size: var(--text-m);
  }

  .toggle {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--muted);
  }

  .actions {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  button {
    height: 24px;
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
    font-size: var(--text-m);
    font-weight: 500;
    white-space: nowrap;
  }

  button.primary {
    border-color: transparent;
    background: var(--action);
    color: var(--on-action);
    font-weight: 600;
  }

  button:disabled {
    opacity: 0.6;
  }
</style>
