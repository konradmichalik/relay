<script lang="ts">
  // The Text/Form switch (⌥⌘F, concept §5.2 and §6.3). It sits in the tab bar, next to "Test file",
  // because the choice belongs to the open tab. Read-only files keep the text view (§6.7).
  import { t } from '../i18n';
  import Icon from '../icons/Icon.svelte';
  import { tooltip } from '../ui/tooltip';

  let {
    view,
    readOnly,
    onView,
  }: {
    view: 'text' | 'form';
    readOnly: boolean;
    onView: (view: 'text' | 'form') => void;
  } = $props();

  const shown = $derived(readOnly ? 'text' : view);

  function show(next: 'text' | 'form'): void {
    if (next === 'form' && readOnly) return;
    onView(next);
  }
</script>

<div class="toggle" role="group" aria-label={t('form.toggle.label')}>
  <button type="button" aria-label={t('form.toggle.text')} use:tooltip={`${t('form.toggle.text')} (⌥⌘F)`} aria-pressed={shown === 'text'} onclick={() => show('text')}>
    <Icon name="code" size={14} />
  </button>
  <button
    type="button"
    aria-label={t('form.toggle.form')}
    use:tooltip={`${t('form.toggle.form')} (⌥⌘F)`}
    aria-pressed={shown === 'form'}
    aria-disabled={readOnly}
    aria-describedby={readOnly ? 'form-read-only' : undefined}
    onclick={() => show('form')}
  >
    <Icon name={readOnly ? 'lock' : 'forms'} size={14} />
  </button>
</div>
{#if readOnly}
  <span id="form-read-only" class="visually-hidden">{t('form.fileReadOnly')}</span>
{/if}

<style>
  .toggle {
    display: flex;
    flex: 0 0 auto;
    padding: 2px;
    border-radius: var(--radius-m);
    background: var(--surface);
  }

  .toggle button {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    justify-content: center;
    width: 28px;
    height: 24px;
    padding: 0;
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

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
