<script lang="ts">
  import { t } from '../i18n';
  import { fileName } from '../state/files';

  let {
    unprotected,
    cursor = null,
  }: {
    /** Private env files `.gitignore` does not cover. */
    unprotected: string[];
    /** 1-based cursor position in the active editor (concept §6.2). */
    cursor?: { line: number; column: number } | null;
  } = $props();
</script>

<footer class="statusbar" aria-label={t('status.label')}>
  <span class="format" title={t('status.format.hint')}>
    {t('status.format')}
    <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="9" /><path d="M12 8h.01M11 12h1v5h1" /></svg>
  </span>
  {#each unprotected as path (path)}
    <span class="warning" title={path}>
      <span class="square" aria-hidden="true"></span>
      {t('status.unprotected', { name: fileName(path) })}
    </span>
  {/each}
  {#if cursor}
    <span class="cursor">{t('status.cursor', { line: String(cursor.line), column: String(cursor.column) })}</span>
  {/if}
</footer>

<style>
  .statusbar {
    display: flex;
    align-items: center;
    gap: 16px;
    min-width: 0;
    padding: 0 12px;
    overflow: hidden;
    background: var(--bar);
    border-top: 1px solid var(--line);
    color: var(--muted);
    font-size: var(--text-s);
    white-space: nowrap;
  }

  .format {
    display: flex;
    align-items: center;
    gap: 4px;
  }

  .warning {
    display: flex;
    align-items: center;
    gap: 6px;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--warn-text);
  }

  .cursor {
    flex: 0 0 auto;
    margin-left: auto;
    font-variant-numeric: tabular-nums;
  }

  .square {
    flex: 0 0 auto;
    width: 8px;
    height: 8px;
    border-radius: 2px;
    background: var(--warn);
  }
</style>
