<script lang="ts">
  import { dispatch } from '../commands';
  import { t } from '../i18n';
</script>

<nav class="sidebar" aria-label={t('sidebar.label')}>
  <div class="header">
    <h2>{t('sidebar.heading')}</h2>
    <button type="button" class="icon-button" aria-label={t('sidebar.import')} onclick={() => dispatch('file.import')}>
      <svg width="14" height="14" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
        <path d="M12 4v11m0 0-4-4m4 4 4-4M5 19h14" />
      </svg>
    </button>
  </div>
  <div class="empty">
    <p>{t('sidebar.empty')}</p>
    <button type="button" class="open" onclick={() => dispatch('file.openFolder')}>
      {t('sidebar.openFolder')}
    </button>
  </div>
</nav>

<style>
  .sidebar {
    display: flex;
    flex-direction: column;
    min-height: 0;
    background: var(--bar);
    border-right: 1px solid var(--line);
  }

  .header {
    display: flex;
    align-items: center;
    height: var(--bar-height);
    padding: 0 8px 0 16px;
  }

  h2 {
    flex: 1;
    margin: 0;
    color: var(--muted);
    font-size: var(--text-s);
    font-weight: 600;
  }

  .icon-button {
    display: flex;
    align-items: center;
    justify-content: center;
    width: var(--row-height);
    height: var(--row-height);
    border: 0;
    border-radius: var(--radius-m);
    background: transparent;
    color: var(--text);
  }

  .empty {
    display: flex;
    flex-direction: column;
    align-items: flex-start;
    gap: 8px;
    padding: 8px 16px;
    font-size: var(--text-m);
    color: var(--muted);
  }

  p {
    margin: 0;
  }

  .open {
    height: var(--control-height);
    padding: 0 10px;
    border: 1px solid var(--line);
    border-radius: var(--radius-m);
    background: var(--content);
    color: var(--ink);
  }
</style>
