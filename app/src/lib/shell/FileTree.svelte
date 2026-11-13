<script lang="ts">
  import { t } from '../i18n';
  import type { FileOutline, HttpFile, RequestOutline } from '../ipc/contract';
  import { buildTree, requestPath, type TreeNode } from '../state/files';
  import { GLYPHS, type LastRun } from '../state/glyphs';
  import { methodColor } from '../response/status';
  import TabMenu from './TabMenu.svelte';
  import { RowMenu } from '../ui/rowMenu.svelte';
  import Icon from '../icons/Icon.svelte';
  import { tooltip } from '../ui/tooltip';

  let {
    files,
    outlineFor,
    glyphFor,
    activePath,
    activeRequest,
    onOpenFile,
    onOpenRequest,
    onExpand,
    root,
    onTest,
    onCopy,
    onSendRequest,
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
    /** Absolute workspace root; folder paths in the tree are relative to it. */
    root: string;
    /** "Test" in the context menu: runs a file or folder (absolute path) in the runner. */
    onTest: (path: string) => void;
    /** "Copy path", "Copy relative path" and "Copy URL" in the context menus. */
    onCopy: (text: string) => void;
    /** "Send" in the context menu of a request: opens its file and sends it. */
    onSendRequest: (path: string, index: number) => void;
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

  // Context menu of files, folders and requests (concept §6.3: "Test").
  type Target =
    | { kind: 'file' | 'folder'; path: string; name: string }
    | { kind: 'request'; path: string; name: string; index: number; url: string };
  const rowMenu = new RowMenu<Target>();
  const menu = $derived(rowMenu.menu);

  function requestLabel(request: RequestOutline): string {
    return request.name ?? requestPath(request.url);
  }

  function glyphTitle(file: HttpFile): string {
    const count = String(file.requestCount);
    return t(`sidebar.badge.${glyphFor(file)}`, { count });
  }
</script>

{#snippet chevron(open: boolean)}
  <Icon name={open ? 'chevron-down' : 'chevron-right'} size={12} />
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
        oncontextmenu={(event) => rowMenu.open(event, { kind: 'file', path: node.path, name: node.relative })}
        onkeydown={(event) => rowMenu.openFromKey(event, { kind: 'file', path: node.path, name: node.relative })}
      >
        <span class="ico file"><Icon name="file-code" size={14} /></span>
        <span class="name">{node.relative.split('/').pop()}</span>
        {#if node.readOnly}
          <span class="lock" use:tooltip={t('sidebar.readOnly')} aria-hidden="true">🔒︎</span>
          <span class="visually-hidden">{t('sidebar.readOnly')}</span>
        {/if}
        <span class="badge" use:tooltip={glyphTitle(node)}>
          <span class="glyph" data-glyph={glyph} aria-hidden="true">{GLYPHS[glyph]}</span><span aria-hidden="true">{node.requestCount}</span>
          <span class="visually-hidden">{glyphTitle(node)}</span>
        </span>
      </button>
    </div>
    {#if expanded}
      <ul>
        {#if outline}
          {@const methodChars = Math.max(3, ...outline.requests.map((request) => request.method.length))}
          {#each outline.requests as request (request.index)}
            {@const current = node.path === activePath && request.index === activeRequest}
            <li>
              <button
                type="button"
                class="row request"
                class:active={current}
                aria-current={current ? 'true' : undefined}
                style:--depth={depth + 1}
                style:--method-chars={methodChars}
                use:tooltip={request.url}
                onclick={() => onOpenRequest(node.path, request.index, false)}
                ondblclick={() => onOpenRequest(node.path, request.index, true)}
                oncontextmenu={(event) => rowMenu.open(event, { kind: 'request', path: node.path, name: requestLabel(request), index: request.index, url: request.url })}
                onkeydown={(event) => rowMenu.openFromKey(event, { kind: 'request', path: node.path, name: requestLabel(request), index: request.index, url: request.url })}
              >
                <span class="method" data-method={methodColor(request.method)}>{request.method}</span>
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
        <button
          type="button"
          class="row folder"
          style:--depth={depth}
          aria-expanded={open}
          onclick={() => toggleFolder(node.path)}
          oncontextmenu={(event) => rowMenu.open(event, { kind: 'folder', path: `${root}/${node.path}`, name: `${node.path}/` })}
          onkeydown={(event) => rowMenu.openFromKey(event, { kind: 'folder', path: `${root}/${node.path}`, name: `${node.path}/` })}
        >
          {@render chevron(open)}
          <span class="ico folder"><Icon name={open ? 'folder-open' : 'folder'} size={14} /></span>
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

{#if menu}
  {@const target = menu}
  <TabMenu x={target.x} y={target.y} label={t('sidebar.contextMenu', { name: target.name })} onClose={rowMenu.close}>
    {#if target.kind === 'request'}
      <button type="button" role="menuitem" onclick={() => rowMenu.pick(target, (picked) => onOpenRequest(picked.path, picked.index, true))}>{t('context.open')}</button>
      <button type="button" role="menuitem" onclick={() => rowMenu.pick(target, (picked) => onSendRequest(picked.path, picked.index))}>{t('context.send')}</button>
      <button type="button" role="menuitem" onclick={() => rowMenu.pick(target, (picked) => onCopy(picked.url))}>{t('context.copyUrl')}</button>
    {:else}
      {#if target.kind === 'file'}
        <button type="button" role="menuitem" onclick={() => rowMenu.pick(target, (picked) => onOpenFile(picked.path, true))}>{t('context.open')}</button>
      {/if}
      <button type="button" role="menuitem" aria-label={t('sidebar.test.label', { name: target.name })} onclick={() => rowMenu.pick(target, (picked) => onTest(picked.path))}>{t('sidebar.test')}</button>
      <button type="button" role="menuitem" onclick={() => rowMenu.pick(target, (picked) => onCopy(picked.path))}>{t('context.copyPath')}</button>
      <button type="button" role="menuitem" onclick={() => rowMenu.pick(target, (picked) => onCopy(picked.name.replace(/\/$/, '')))}>{t('context.copyRelativePath')}</button>
    {/if}
  </TabMenu>
{/if}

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

  .ico {
    display: inline-flex;
    flex: 0 0 auto;
    color: var(--action);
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
    background: var(--selection);
    font-weight: 500;
  }

  .method {
    flex: 0 0 auto;
    /* The longest method of the file sets the column, so GET-only files stay compact. */
    width: calc(var(--method-chars, 3) * 1ch);
    font-family: var(--font-code);
    font-size: var(--text-s);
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

  /* Forced colours drop backgrounds and shadows; a system-colour line keeps the state visible. */
  @media (forced-colors: active) {
    .request.active {
      outline: 1px solid Highlight;
      outline-offset: -1px;
    }
  }
</style>
