<script lang="ts">
  import { t } from './lib/i18n';
  import EmptyState from './lib/shell/EmptyState.svelte';
  import Sidebar from './lib/shell/Sidebar.svelte';
  import TitleBar from './lib/shell/TitleBar.svelte';
</script>

<div class="window">
  <TitleBar />
  <div class="columns">
    <Sidebar />
    <main class="pane editor" aria-label={t('editor.label')}>
      <div class="pane-bar"></div>
      <EmptyState title={t('editor.empty.title')} hint={t('editor.empty.hint')} />
    </main>
    <section class="pane response" aria-label={t('response.label')}>
      <div class="pane-bar"></div>
      <EmptyState title={t('response.empty.title')} hint={t('response.empty.hint')} />
    </section>
  </div>
  <footer class="statusbar" aria-label={t('status.label')}>
    <span>{t('status.format')}</span>
  </footer>
</div>

<style>
  .window {
    display: grid;
    grid-template-rows: var(--titlebar-height) minmax(0, 1fr) var(--statusbar-height);
    height: 100vh;
  }

  .columns {
    display: grid;
    grid-template-columns: var(--sidebar-width) minmax(var(--editor-min), 1fr) minmax(var(--response-min), 1fr);
    min-height: 0;
  }

  .pane {
    display: flex;
    flex-direction: column;
    min-width: 0;
    min-height: 0;
    background: var(--content);
  }

  .response {
    border-left: 1px solid var(--line);
  }

  .pane-bar {
    flex: 0 0 var(--bar-height);
    background: var(--bar);
    border-bottom: 1px solid var(--line);
  }

  .statusbar {
    display: flex;
    align-items: center;
    gap: 12px;
    padding: 0 12px;
    background: var(--bar);
    border-top: 1px solid var(--line);
    color: var(--muted);
    font-size: var(--text-s);
  }

  /* Placeholder for the narrow layout of M2-11: the response moves under the editor. */
  @media (max-width: 1099px) {
    .columns {
      grid-template-columns: minmax(0, 1fr);
      grid-template-rows: minmax(0, 1fr) minmax(0, 1fr);
    }

    .columns > :global(nav) {
      display: none;
    }

    .response {
      border-top: 1px solid var(--line);
      border-left: 0;
    }
  }
</style>
