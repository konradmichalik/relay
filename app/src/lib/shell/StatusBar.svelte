<script lang="ts">
  import { t } from '../i18n';
  import type { Dialect, Environment, SpecSummary } from '../ipc/contract';
  import { environmentTone } from '../state/environment';
  import { fileName } from '../state/files';
  import Icon from '../icons/Icon.svelte';
  import { tooltip } from '../ui/tooltip';

  let {
    unprotected,
    workspaceRoot = null,
    save = null,
    environment = null,
    cursor = null,
    dialect = null,
    invalidSpecs = [],
    onSpecs = null,
  }: {
    /** Private env files `.gitignore` does not cover. */
    unprotected: string[];
    /** The open folder: the app watches it, so it is "in sync" while it is open. */
    workspaceRoot?: string | null;
    /** Whether the active file has unsaved changes; `null` without an open file. */
    save?: 'saved' | 'unsaved' | null;
    /** The selected environment, named on the right. */
    environment?: Environment | null;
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
  // "Sites/bookshelf": where the folder is, without the home directory in front.
  const place = $derived(workspaceRoot ? workspaceRoot.split('/').filter(Boolean).slice(-2).join('/') : '');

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
  {#if workspaceRoot}
    <span class="sync" use:tooltip={workspaceRoot}><span class="dot ok" aria-hidden="true"></span>{t('status.sync')} · {place}</span>
  {/if}
  {#if save}
    <span class="save" class:unsaved={save === 'unsaved'}>{save === 'unsaved' ? t('status.unsaved') : t('status.saved')}</span>
  {/if}
  <span class="format" use:tooltip={t('status.format.hint')}>
    {t('status.format')}
    <span class="visually-hidden">, {t('status.format.hint')}</span>
    <Icon name="info-circle" size={11} />
  </span>
  <span class="encoding">UTF-8</span>
  {#if dialect && dialect !== 'jetBrains'}
    <span class="dialect" use:tooltip={t('status.dialect.hint')} data-dialect={dialect}>
      <Icon name="code" size={11} />
      {t(DIALECT_LABELS[dialect])}
      <span class="visually-hidden">, {t('status.dialect.hint')}</span>
    </span>
  {/if}
  {#each unprotected as path (path)}
    <span class="warning" use:tooltip={path}>
      <span class="square" aria-hidden="true"></span>
      {t('status.unprotected', { name: fileName(path) })}
    </span>
  {/each}
  {#each invalidSpecs as spec, index (spec.id)}
    <button
      type="button"
      class="warning spec"
      use:tooltip={spec.problems[0]?.message ?? ''}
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
  {#if environment || cursor}
    <span class="right">
      {#if environment}
        <span class="environment" data-tone={environmentTone(environment)}><span class="dot" aria-hidden="true"></span>{environment.name}</span>
      {/if}
      {#if cursor}
        <span class="cursor">{t('status.cursor', { line: String(cursor.line), column: String(cursor.column) })}</span>
      {/if}
    </span>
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

  .sync,
  .save,
  .environment {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .save.unsaved {
    color: var(--warn-text);
  }

  .dot {
    flex: 0 0 auto;
    width: 6px;
    height: 6px;
    border-radius: 999px;
    background: var(--muted);
  }

  .dot.ok {
    background: var(--ok);
  }

  .environment[data-tone='warn'] .dot {
    background: var(--warn);
  }

  .environment[data-tone='risk'] .dot {
    background: var(--risk);
  }

  .cursor {
    flex: 0 0 auto;
    font-variant-numeric: tabular-nums;
  }

  .right {
    display: flex;
    flex: 0 0 auto;
    align-items: center;
    gap: 16px;
    margin-left: auto;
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
