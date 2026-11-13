<script lang="ts">
  // The one place that draws an icon: Tabler Icons (MIT), outline, 24 px grid, in the text colour.
  // Decorative: the label next to it or on its button carries the meaning. `draw` is the check mark
  // that draws itself (concept §6.5); the class lets a caller spin or rotate the icon.
  import { ICONS, type IconName } from './paths';

  let {
    name,
    size = 16,
    stroke = 2,
    draw = false,
    class: className = '',
    style = undefined,
  }: {
    name: IconName;
    size?: number;
    stroke?: number;
    draw?: boolean;
    class?: string;
    style?: string;
  } = $props();
</script>

<svg
  class="icon {className}"
  class:draw
  width={size}
  height={size}
  viewBox="0 0 24 24"
  fill="none"
  stroke="currentColor"
  stroke-width={stroke}
  stroke-linecap="round"
  stroke-linejoin="round"
  {style}
  aria-hidden="true"
>
  {#each ICONS[name] as [tag, attributes], index (index)}
    <svelte:element this={tag} {...attributes} />
  {/each}
</svg>

<style>
  .icon {
    flex: 0 0 auto;
  }

  @media (prefers-reduced-motion: no-preference) {
    @keyframes icon-draw {
      from {
        stroke-dashoffset: 24;
      }
      to {
        stroke-dashoffset: 0;
      }
    }

    .draw :global(path) {
      stroke-dasharray: 24;
      animation: icon-draw var(--duration-slow) var(--ease) 200ms both;
    }
  }
</style>
