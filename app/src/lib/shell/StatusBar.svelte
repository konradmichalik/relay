<script lang="ts">
  import { t } from '../i18n';
  import type { Dialect, SpecSummary } from '../ipc/contract';
  import { fileName } from '../state/files';

  let {
    unprotected,
    cursor = null,
    dialect = null,
    invalidSpecs = [],
    onSpecs = null,
  }: {
    /** Private env files `.gitignore` does not cover. */
    unprotected: string[];
    /** 1-based cursor position in the active editor (concept §6.2). */
    cursor?: { line: number; column: number } | null;
    /** Dialect of the active file; anything but `jetBrains` is named next to the format. */
    dialect?: Dialect | null;
    /** Specs that could not be read (concept §7.6); their features are off, nothing else is. */
    invalidSpecs?: SpecSummary[];
    /** Opens Settings › Workspace, where the specs are listed. */
    onSpecs?: (() => void) | null;
  } = $props();

  const id = $props.id();

  function specLocation(spec: SpecSummary): string {
    const problem = spec.problems[0];
    if (!problem) return spec.id;
    return problem.line === null ? problem.file : `${problem.file}:${problem.line}`;
  }

  const DIALECT_LABELS = {
    restClient: 'status.dialect.restClient',
    httpYac: 'status.dialect.httpYac',
    mixed: 'status.dialect.mixed',
  } as const;
</script>

<footer class="statusbar" aria-label={t('status.label')}>
  <span class="format" title={t('status.format.hint')}>
    {t('status.format')}
    <span class="visually-hidden">, {t('status.format.hint')}</span>
    <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" aria-hidden="true"><circle cx="12" cy="12" r="9" /><path d="M12 8h.01M11 12h1v5h1" /></svg>
  </span>
  {#if dialect && dialect !== 'jetBrains'}
    <span class="dialect" title={t('status.dialect.hint')} data-dialect={dialect}>
      <svg width="11" height="11" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><path d="M7 7h10M7 12h6M7 17h4" /><path d="M17 14l3 3-3 3" /></svg>
      {t(DIALECT_LABELS[dialect])}
      <span class="visually-hidden">, {t('status.dialect.hint')}</span>
    </span>
  {/if}
  {#each unprotected as path (path)}
    <span class="warning" title={path}>
      <span class="square" aria-hidden="true"></span>
      {t('status.unprotected', { name: fileName(path) })}
    </span>
  {/each}
  {#each invalidSpecs as spec, index (spec.id)}
    <button
      type="button"
      class="warning spec"
      title={spec.problems[0]?.message ?? ''}
      aria-describedby={spec.problems[0] ? `${id}-spec-${index}` : undefined}
      onclick={() => onSpecs?.()}
    >
      <span class="square" aria-hidden="true"></span>
      {t('status.specInvalid', { location: specLocation(spec) })}
    </button>
    {#if spec.problems[0]}
      <span id="{id}-spec-{index}" class="visually-hidden">{spec.problems[0].message}</span>
    {/if}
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

  .dialect {
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    color: var(--text);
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

  .spec {
    height: 18px;
    padding: 0 4px;
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    font: inherit;
  }

  .spec:hover {
    background: var(--selection);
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

  .visually-hidden {
    position: absolute;
    width: 1px;
    height: 1px;
    overflow: hidden;
    clip-path: inset(50%);
    white-space: nowrap;
  }
</style>
