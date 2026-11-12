<script lang="ts">
  // The redirects the engine followed (concept §6.7, "chain visible"): each hop, then the final
  // status with the URL the last redirect pointed to.
  import { t } from '../i18n';
  import type { Redirect } from '../ipc/contract';
  import { statusTone } from './status';

  let { redirects, status }: { redirects: Redirect[]; status: number } = $props();

  const id = $props.id();

  const label = $derived(
    t(redirects.length === 1 ? 'response.redirects.labelOne' : 'response.redirects.label', { count: String(redirects.length) }),
  );
</script>

<div class="chain">
  <span id="{id}-title">{label}</span>
  <ol aria-labelledby="{id}-title" class="selectable">
    {#each redirects as hop, index (index)}
      <li><span class="code {statusTone(hop.status)}">{hop.status}</span> <span class="url">{hop.url}</span></li>
    {/each}
    <li class="final"><span class="code {statusTone(status)}">{status}</span> <span class="url">{redirects.at(-1)?.location}</span></li>
  </ol>
</div>

<style>
  .chain {
    flex: 0 0 auto;
    display: flex;
    flex-direction: column;
    gap: 4px;
    padding: 8px 16px;
    border-bottom: 1px solid var(--line);
    font-size: var(--text-s);
    color: var(--muted);
  }

  ol {
    display: flex;
    flex-direction: column;
    gap: 2px;
    margin: 0;
    padding: 0;
    list-style: none;
    font-family: var(--font-code);
  }

  li {
    display: flex;
    align-items: baseline;
    gap: 8px;
    min-width: 0;
  }

  li + li::before {
    content: '↳' / '';
    font-family: var(--font-code);
    color: var(--muted);
  }

  .code {
    flex: 0 0 auto;
    font-weight: 600;
    color: var(--text);
  }

  .code.ok {
    color: var(--ok-text);
  }

  .code.warn {
    color: var(--warn-text);
  }

  .code.risk {
    color: var(--risk-text);
  }

  .url {
    color: var(--text);
    overflow-wrap: anywhere;
  }

  .final {
    font-family: var(--font-ui);
  }
</style>
