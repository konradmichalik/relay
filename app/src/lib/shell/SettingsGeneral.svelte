<script lang="ts">
  // Settings › General (concept §6.9): interface language and what the window shows on launch.
  // Editor options and the update check come with their features (M4-05 for the update check).
  import { LANGUAGES, t, type MessageKey } from '../i18n';
  import type { Language } from '../ipc/contract';
  import { LAUNCH_BEHAVIOURS, type LaunchBehaviour } from '../state/launch';
  import type { SettingsStore } from '../state/settings.svelte';

  let { settings }: { settings: SettingsStore } = $props();

  const LANGUAGE_LABELS: Record<Language, MessageKey> = {
    system: 'settings.language.system',
    en: 'settings.language.en',
    de: 'settings.language.de',
  };
  const LAUNCH_LABELS: Record<LaunchBehaviour, MessageKey> = {
    welcome: 'settings.launch.welcome',
    reopen: 'settings.launch.reopen',
  };
  // English and Deutsch are written in their own language, so they need no translation; the lang
  // attribute lets a screen reader pronounce them that way.
  const LANG_ATTRIBUTE: Record<Language, string | undefined> = { system: undefined, en: 'en', de: 'de' };

  const locked = $derived(settings.languageLocked);
</script>

<fieldset class="group" aria-describedby={locked ? 'language-unsaved language-hint' : 'language-hint'}>
  <legend>{t('settings.language')}</legend>
  <div class="row">
    {#each LANGUAGES as language (language)}
      <label class="choice" lang={LANG_ATTRIBUTE[language]}>
        <input
          type="radio"
          name="language"
          value={language}
          checked={settings.language === language}
          disabled={locked}
          onchange={() => void settings.setLanguage(language)}
        />
        {t(LANGUAGE_LABELS[language])}
      </label>
    {/each}
  </div>
  {#if locked}
    <p id="language-unsaved" class="warn">{t('settings.language.unsaved')}</p>
  {/if}
  {#if settings.languageError}
    <p class="error" role="alert">{settings.languageError}</p>
  {/if}
  <p id="language-hint" class="hint">{t('settings.language.hint')}</p>
</fieldset>

<fieldset class="group">
  <legend>{t('settings.launch')}</legend>
  <div class="column">
    {#each LAUNCH_BEHAVIOURS as launch (launch)}
      <label class="choice">
        <input type="radio" name="launch" value={launch} checked={settings.launch === launch} onchange={() => settings.setLaunch(launch)} />
        {t(LAUNCH_LABELS[launch])}
      </label>
    {/each}
  </div>
</fieldset>

<style>
  .group {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    border: 0;
  }

  legend {
    margin: 0 0 2px;
    padding: 0;
    color: var(--ink);
    font-size: var(--text-m);
    font-weight: 600;
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 16px;
  }

  .column {
    display: flex;
    flex-direction: column;
    gap: 6px;
  }

  .choice {
    display: flex;
    align-items: center;
    gap: 6px;
    color: var(--text);
    font-size: var(--text-m);
  }

  input {
    margin: 0;
    accent-color: var(--action);
  }

  .hint,
  .warn,
  .error {
    margin: 0;
    font-size: var(--text-s);
  }

  .hint {
    color: var(--muted);
  }

  .warn {
    color: var(--warn-text);
  }

  .error {
    color: var(--risk-text);
  }
</style>
