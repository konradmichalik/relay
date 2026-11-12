<script lang="ts">
  import { t } from '../i18n';
  import type { FileOutline, HttpFile, RequestOutline } from '../ipc/contract';
  import { buildTree, requestPath, type TreeNode } from '../state/files';
  import { GLYPHS, type LastRun } from '../state/glyphs';
  import { isWritingMethod } from '../state/guard';

  let {
    files,
    outlineFor,
    glyphFor,
    activePath,
    activeRequest,
    onOpenFile,
    onOpenRequest,
    onExpand,
  }: {
    files: HttpFile[];
    outlineFor: (path: string) => FileOutline | null;
    glyphFor: (file: HttpFile) => LastRun;
    activePath: string | null;
    activeRequest: number | null;
    /** `keep` is false for a single click (preview tab), true for a double click. */
    onOpenFile: (path: string, keep: boolean) => void;
    onOpenRequest: (path: string, index: number, keep: boolean) => void;
    onExpand: (path: string) => void;
  } = $props();

  const tree = $derived(buildTree(files));
  let collapsedFolders = $state<Record<string, boolean>>({});
  let expandedFiles = $state<Record<string, boolean>>({});

  // The active file opens up, so the request under the cursor is visible in the tree.
  $effect(() => {
    if (activePath && expandedFiles[activePath] === undefined) {
      expandedFiles = { ...expandedFiles, [activePath]: true };
    }
  });

  function toggleFile(path: string): void {
    const expanded = !expandedFiles[path];
    expandedFiles = { ...expandedFiles, [path]: expanded };
    if (expanded) {
      onExpand(path);
    }
  }

  function toggleFolder(path: string): void {
    collapsedFolders = { ...collapsedFolders, [path]: !collapsedFolders[path] };
  }

  function methodTier(method: string): 'read' | 'write' | 'destroy' {
    if (method.toUpperCase() === 'DELETE') {
      return 'destroy';
    }
    return isWritingMethod(method) ? 'write' : 'read';
  }

  function requestLabel(request: RequestOutline): string {
    return request.name ?? requestPath(request.url);
  }

  function glyphTitle(file: HttpFile): string {
    const count = String(file.requestCount);
    return t(`sidebar.badge.${glyphFor(file)}`, { count });
  }
</script>

{#snippet chevron(open: boolean)}
  <svg class="chevron" width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" aria-hidden="true">
    <path d={open ? 'm6 9 6 6 6-6' : 'm9 6 6 6-6 6'} />
  </svg>
{/snippet}

{#snippet file(node: HttpFile, depth: number)}
  {@const expanded = expandedFiles[node.path] ?? false}
  {@const glyph = glyphFor(node)}
  {@const outline = expanded ? outlineFor(node.path) : null}
  <li>
    <div class="row file" class:active={node.path === activePath} style:--depth={depth}>
      <button type="button" class="toggle" aria-expanded={expanded} aria-label={t('sidebar.requests', { name: node.relative })} onclick={() => toggleFile(node.path)}>
        {@render chevron(expanded)}
      </button>
      <button
        type="button"
        class="open"
        aria-current={node.path === activePath ? 'page' : undefined}
        onclick={() => onOpenFile(node.path, false)}
        ondblclick={() => onOpenFile(node.path, true)}
      >
        <span class="name">{node.relative.split('/').pop()}</span>
        {#if node.readOnly}
          <span class="lock" title={t('sidebar.readOnly')}>🔒︎</span>
        {/if}
        <span class="badge" title={glyphTitle(node)}>
          <span class="glyph" data-glyph={glyph} aria-hidden="true">{GLYPHS[glyph]}</span><span aria-hidden="true">{node.requestCount}</span>
          <span class="visually-hidden">{glyphTitle(node)}</span>
        </span>
      </button>
    </div>
    {#if expanded}
      <ul>
        {#if outline}
          {#each outline.requests as request (request.index)}
            {@const current = node.path === activePath && request.index === activeRequest}
            <li>
              <button
                type="button"
                class="row request"
                class:active={current}
                aria-current={current ? 'true' : undefined}
                style:--depth={depth + 1}
                title={request.url}
                onclick={() => onOpenRequest(node.path, request.index, false)}
                ondblclick={() => onOpenRequest(node.path, request.index, true)}
              >
                <span class="method" data-tier={methodTier(request.method)}>{request.method}</span>
                <span class="name">{requestLabel(request)}</span>
              </button>
            </li>
          {:else}
            <li class="row hint" style:--depth={depth + 1}>{t('sidebar.noRequests')}</li>
          {/each}
        {:else}
          <li class="row hint" style:--depth={depth + 1}>{t('sidebar.loading')}</li>
        {/if}
      </ul>
    {/if}
  </li>
{/snippet}

{#snippet nodes(children: TreeNode[], depth: number)}
  {#each children as node (node.kind === 'file' ? node.file.path : `dir:${node.path}`)}
    {#if node.kind === 'file'}
      {@render file(node.file, depth)}
    {:else}
      {@const open = !collapsedFolders[node.path]}
      <li>
        <button type="button" class="row folder" style:--depth={depth} aria-expanded={open} onclick={() => toggleFolder(node.path)}>
          {@render chevron(open)}
          <span class="name">{node.name}</span>
        </button>
        {#if open}
          <ul>{@render nodes(node.children, depth + 1)}</ul>
        {/if}
      </li>
    {/if}
  {/each}
{/snippet}

<ul class="tree">{@render nodes(tree.children, 0)}</ul>

<style>
  ul {
    margin: 0;
    padding: 0;
    list-style: none;
  }

  .tree {
    padding: 0 8px 8px;
  }

  .row {
    display: flex;
    align-items: center;
    gap: 4px;
    width: 100%;
    height: var(--row-height);
    padding: 0 8px 0 calc(8px + var(--depth) * 16px);
    border: 0;
    border-radius: var(--radius-m);
    background: transparent;
    color: var(--text);
    text-align: left;
    white-space: nowrap;
  }

  .row.file {
    padding: 0 0 0 calc(8px + var(--depth) * 16px);
  }

  .row.active {
    color: var(--ink);
  }

  .folder {
    color: var(--ink);
  }

  .toggle {
    display: flex;
    align-items: center;
    justify-content: center;
    width: 16px;
    height: var(--row-height);
    padding: 0;
    border: 0;
    background: transparent;
    color: inherit;
  }

  .open {
    flex: 1;
    display: flex;
    align-items: center;
    gap: 4px;
    min-width: 0;
    height: var(--row-height);
    padding: 0 8px 0 0;
    border: 0;
    border-radius: var(--radius-m);
    background: transparent;
    color: inherit;
    text-align: left;
  }

  .name {
    flex: 1;
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
  }

  .file.active .name {
    font-weight: 500;
  }

  .badge {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    color: var(--muted);
    font-family: var(--font-code);
    font-size: var(--text-s);
  }

  .glyph {
    font-weight: 600;
  }

  .glyph[data-glyph='passed'] {
    color: var(--ok-text);
  }

  .glyph[data-glyph='failed'] {
    color: var(--risk-text);
  }

  .glyph[data-glyph='notRun'] {
    color: var(--muted);
  }

  .lock {
    color: var(--muted);
    font-size: var(--text-s);
  }

  .request {
    gap: 8px;
    padding-left: calc(8px + var(--depth) * 16px + 16px);
  }

  .request.active {
    background: var(--line);
    font-weight: 500;
  }

  .method {
    flex: 0 0 auto;
    width: 44px;
    font-family: var(--font-code);
    font-size: var(--text-s);
  }

  /* Methods in three tiers by effect (concept §6.4): reading, writing, destructive. */
  .method[data-tier='read'] {
    color: var(--muted);
  }

  .method[data-tier='write'] {
    color: var(--ink);
    font-weight: 500;
  }

  .method[data-tier='destroy'] {
    color: var(--risk-text);
    font-weight: 500;
  }

  .hint {
    padding-left: calc(8px + var(--depth) * 16px + 16px);
    color: var(--muted);
    font-size: var(--text-m);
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
