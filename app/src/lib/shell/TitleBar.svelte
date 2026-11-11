<script lang="ts">
  import { dispatch } from '../commands';
  import { t } from '../i18n';

  const workspace = t('titlebar.workspace.none');
  const environment = t('titlebar.environment.none');
</script>

<!-- The overlay title bar has no native drag area; Tauri moves the window from marked elements. -->
<header class="titlebar" aria-label={t('titlebar.label')} data-tauri-drag-region>
  <button
    type="button"
    class="icon-button"
    aria-label={t('titlebar.toggleSidebar')}
    onclick={() => dispatch('view.toggleSidebar')}
  >
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
      <rect x="3" y="5" width="18" height="14" rx="2" />
      <path d="M9 5v14" />
    </svg>
  </button>

  <button
    type="button"
    class="workspace"
    aria-label={t('titlebar.workspace', { name: workspace })}
    onclick={() => dispatch('file.openFolder')}
  >
    {workspace}
  </button>

  <label class="jump">
    <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" aria-hidden="true">
      <circle cx="11" cy="11" r="7" />
      <path d="m20 20-3.5-3.5" />
    </svg>
    <input type="text" aria-label={t('titlebar.jumpTo')} placeholder={t('titlebar.jumpTo.placeholder')} />
    <kbd>⌘K</kbd>
  </label>

  <button
    type="button"
    class="environment"
    aria-label={t('titlebar.environment', { name: environment })}
    onclick={() => dispatch('run.switchEnvironment')}
  >
    <span class="env-square" aria-hidden="true"></span>
    {environment}
    <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true">
      <path d="m6 9 6 6 6-6" />
    </svg>
  </button>
</header>

<style>
  .titlebar {
    --env-color: var(--line);

    display: flex;
    align-items: center;
    gap: 12px;
    height: var(--titlebar-height);
    /* Room for the traffic lights placed by `trafficLightPosition`. */
    padding: 0 12px 0 84px;
    background: var(--bar);
    border-bottom: 1px solid var(--line);
    box-shadow: inset 0 var(--env-line) 0 var(--env-color);
  }

  .icon-button,
  .workspace {
    display: flex;
    align-items: center;
    height: var(--control-height);
    border: 0;
    border-radius: var(--radius-m);
    background: transparent;
  }

  .icon-button {
    justify-content: center;
    width: var(--control-height);
    color: var(--text);
  }

  .workspace {
    padding: 0 8px;
    color: var(--ink);
    font-weight: 600;
  }

  .jump {
    flex: 1 1 240px;
    max-width: 420px;
    margin: 0 auto;
    display: flex;
    align-items: center;
    gap: 8px;
    height: var(--control-height);
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--muted);
  }

  .jump:focus-within {
    outline: 2px solid var(--action);
    outline-offset: 1px;
  }

  .jump input {
    flex: 1;
    min-width: 0;
    border: 0;
    background: transparent;
    color: var(--ink);
    outline: none;
  }

  .jump input::placeholder {
    color: var(--muted);
  }

  .jump kbd {
    font-size: var(--text-s);
    color: var(--text);
  }

  .environment {
    display: flex;
    align-items: center;
    gap: 8px;
    height: var(--control-height);
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
    font-weight: 500;
  }

  .env-square {
    width: 8px;
    height: 8px;
    border-radius: 2px;
    background: var(--env-color);
  }
</style>
