<script lang="ts">
  // "Environment & spec" under the file tree (Signal boards): the env files the folder holds and its
  // API specs, so the places variables and docs come from are visible. An env file opens the
  // variables screen (the editor opens only `.http` files), a spec opens the spec settings.
  import { t } from '../i18n';
  import Icon from '../icons/Icon.svelte';
  import type { EnvFile } from '../ipc/contract';
  import type { SpecCoverage, SpecSummary } from '../ipc/spec-contract';
  import { tooltip } from '../ui/tooltip';

  let {
    envFiles,
    environment,
    specs,
    coverage,
    onOpenVariables,
    onOpenSpecs,
  }: {
    envFiles: EnvFile[];
    environment: string | null;
    specs: SpecSummary[];
    coverage: SpecCoverage | null;
    onOpenVariables: () => void;
    onOpenSpecs: () => void;
  } = $props();

  const id = $props.id();
  // Covered over total only makes sense for one spec: the coverage counts every ready spec together.
  const single = $derived(specs.filter((spec) => spec.state === 'ready').length === 1);

  const specName = (spec: SpecSummary): string => (spec.source.kind === 'file' ? spec.source.relative : spec.source.url.replace(/^https?:\/\//, ''));
  const invalidReason = (spec: SpecSummary): string => spec.problems[0]?.message ?? '';

  function specBadge(spec: SpecSummary): string {
    if (spec.state === 'invalid') return '!';
    return single && coverage ? `${coverage.covered}/${coverage.total}` : String(spec.operationCount);
  }

  const envLabel = (file: EnvFile): string => (file.gitignored || file.kind === 'public' ? file.relative : `${file.relative}, ${t('sidebar.envSpec.unprotected')}`);
  const envHint = (file: EnvFile): string =>
    file.kind === 'private' && !file.gitignored ? `${file.relative}: ${t('sidebar.envSpec.unprotected')}` : t(file.kind === 'private' ? 'sidebar.envSpec.privateHint' : 'sidebar.envSpec.publicHint');
  const specLabel = (spec: SpecSummary): string => (spec.state === 'invalid' ? `${specName(spec)}, ${t('sidebar.envSpec.specInvalid', { message: invalidReason(spec) })}` : specName(spec));
</script>

{#if envFiles.length > 0 || specs.length > 0}
  <section class="group" role="group" aria-labelledby="{id}-title">
    <h3 id="{id}-title">{t('sidebar.envSpec')}</h3>
    {#each envFiles as file (file.path)}
      <button type="button" class="row" aria-label={envLabel(file)} use:tooltip={envHint(file)} onclick={onOpenVariables}>
        <span class="icon env"><Icon name="key" size={14} /></span>
        <span class="name">{file.relative}</span>
        {#if file.kind === 'private' && !file.gitignored}
          <span class="warn"><Icon name="alert-triangle" size={12} /></span>
        {/if}
        {#if file.kind === 'private' && environment}<span class="badge">{environment}</span>{/if}
      </button>
    {/each}
    {#each specs as spec (spec.id)}
      <button type="button" class="row" aria-label={specLabel(spec)} use:tooltip={spec.state === 'invalid' ? specLabel(spec) : t('sidebar.envSpec.specHint')} onclick={onOpenSpecs}>
        <span class="icon spec" class:invalid={spec.state === 'invalid'}><Icon name={spec.state === 'invalid' ? 'alert-triangle' : 'api'} size={14} /></span>
        <span class="name">{specName(spec)}</span>
        <span class="badge" class:invalid={spec.state === 'invalid'}>{specBadge(spec)}</span>
      </button>
    {/each}
  </section>
{/if}

<style>
  .group {
    flex: 0 0 auto;
    padding: 8px 8px 4px;
    border-top: 1px solid var(--line);
  }

  h3 {
    margin: 0 8px 4px;
    color: var(--muted);
    font-size: var(--text-s);
    font-weight: 600;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 8px;
    width: 100%;
    height: var(--row-height);
    padding: 0 8px;
    border: 0;
    border-radius: var(--radius-m);
    background: transparent;
    color: var(--text);
    font-size: var(--text-m);
    text-align: left;
  }

  .row:hover {
    background: var(--selection);
  }

  .icon {
    display: inline-flex;
    flex: 0 0 auto;
  }

  .icon.env {
    color: var(--warn);
  }

  .icon.spec {
    color: var(--method-get);
  }

  .icon.invalid {
    color: var(--risk-text);
  }

  .name {
    flex: 1 1 auto;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .warn {
    display: inline-flex;
    flex: 0 0 auto;
    color: var(--warn-text);
  }

  .badge {
    flex: 0 0 auto;
    color: var(--muted);
    font-family: var(--font-code);
    font-size: var(--text-s);
  }

  .badge.invalid {
    color: var(--risk-text);
    font-weight: 700;
  }
</style>
