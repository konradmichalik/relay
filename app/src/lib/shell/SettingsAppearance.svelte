<script lang="ts">
  // Settings › Appearance: theme, font and text size are real settings; contrast and motion follow
  // macOS and are only explained, not offered as controls without function.
  import { t, type MessageKey } from '../i18n';
  import { FONTS, TEXT_SIZES, THEMES, type Font, type TextSize, type Theme } from '../state/appearance';
  import type { SettingsStore } from '../state/settings.svelte';

  let { settings }: { settings: SettingsStore } = $props();

  const LABELS: Record<TextSize, MessageKey> = {
    small: 'settings.textSize.small',
    default: 'settings.textSize.default',
    large: 'settings.textSize.large',
  };
  const FONT_LABELS: Record<Font, MessageKey> = {
    plex: 'settings.font.plex',
    system: 'settings.font.system',
  };
  const THEME_LABELS: Record<Theme, MessageKey> = {
    system: 'settings.theme.system',
    light: 'settings.theme.light',
    dark: 'settings.theme.dark',
  };
</script>

<fieldset class="group">
  <legend>{t('settings.theme')}</legend>
  <div class="row">
    {#each THEMES as theme (theme)}
      <label class="choice">
        <input type="radio" name="theme" value={theme} checked={settings.theme === theme} onchange={() => settings.setTheme(theme)} />
        {t(THEME_LABELS[theme])}
      </label>
    {/each}
  </div>
</fieldset>

<fieldset class="group">
  <legend>{t('settings.font')}</legend>
  <div class="row">
    {#each FONTS as font (font)}
      <label class="choice">
        <input type="radio" name="font" value={font} checked={settings.font === font} onchange={() => settings.setFont(font)} />
        {t(FONT_LABELS[font])}
      </label>
    {/each}
  </div>
</fieldset>

<fieldset class="group">
  <legend>{t('settings.textSize')}</legend>
  <div class="row">
    {#each TEXT_SIZES as size (size)}
      <label class="choice">
        <input type="radio" name="text-size" value={size} checked={settings.textSize === size} onchange={() => settings.setTextSize(size)} />
        {t(LABELS[size])}
      </label>
    {/each}
  </div>
</fieldset>

<dl class="group">
  <dt>{t('settings.contrast')}</dt>
  <dd>{t('settings.contrast.system')}</dd>
  <dt>{t('settings.motion')}</dt>
  <dd>{t('settings.motion.system')}</dd>
</dl>

<style>
  .group {
    display: flex;
    flex-direction: column;
    gap: 6px;
    margin: 0;
    padding: 0;
    border: 0;
  }

  legend,
  dt {
    margin: 0 0 2px;
    padding: 0;
    color: var(--ink);
    font-size: var(--text-m);
    font-weight: 600;
  }

  dd {
    margin: 0 0 8px;
    color: var(--muted);
    font-size: var(--text-m);
  }

  .row {
    display: flex;
    flex-wrap: wrap;
    gap: 16px;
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
</style>
