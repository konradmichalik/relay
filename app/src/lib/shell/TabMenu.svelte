<script lang="ts">
  // A small popup menu at a fixed position: the tab context menu and the "+n" list of all tabs.
  import { onMount, type Snippet } from 'svelte';

  let {
    x,
    y,
    label,
    onClose,
    children,
  }: { x: number; y: number; label: string; onClose: () => void; children: Snippet } = $props();

  let menu: HTMLDivElement;

  onMount(() => {
    const first = menu.querySelector<HTMLElement>('input, [role="menuitem"]');
    first?.focus();
  });

  function items(): HTMLElement[] {
    return [...menu.querySelectorAll<HTMLElement>('[role="menuitem"]')];
  }

  function onKey(event: KeyboardEvent): void {
    if (event.key === 'Escape') {
      event.preventDefault();
      event.stopPropagation();
      onClose();
      return;
    }
    if (event.key !== 'ArrowDown' && event.key !== 'ArrowUp') {
      return;
    }
    event.preventDefault();
    const list = items();
    const current = list.indexOf(document.activeElement as HTMLElement);
    const step = event.key === 'ArrowDown' ? 1 : -1;
    list[(current + step + list.length) % list.length]?.focus();
  }
</script>

<div class="backdrop" aria-hidden="true" onpointerdown={onClose}></div>
<div
  bind:this={menu}
  class="menu"
  role="menu"
  tabindex="-1"
  aria-label={label}
  style:left={`${x}px`}
  style:top={`${y}px`}
  onkeydown={onKey}
  onfocusout={(event) => {
    if (!menu.contains(event.relatedTarget as Node | null)) onClose();
  }}
>
  {@render children()}
</div>

<style>
  .backdrop {
    position: fixed;
    inset: 0;
    z-index: 30;
  }

  .menu {
    position: fixed;
    z-index: 31;
    display: flex;
    flex-direction: column;
    min-width: 180px;
    max-width: 320px;
    max-height: 60vh;
    overflow: auto;
    padding: 4px;
    border: 1px solid var(--line);
    border-radius: var(--radius-l);
    background: var(--content);
    box-shadow: 0 8px 24px rgb(20 23 28 / 16%);
  }

  .menu :global([role='menuitem']) {
    display: flex;
    align-items: center;
    gap: 8px;
    height: var(--row-height);
    padding: 0 8px;
    border: 0;
    border-radius: var(--radius-s);
    background: transparent;
    color: var(--ink);
    text-align: left;
    white-space: nowrap;
  }

  .menu :global([role='menuitem']:hover),
  .menu :global([role='menuitem']:focus-visible) {
    background: var(--selection);
  }
</style>
