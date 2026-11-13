<script lang="ts">
  // The app icon (src-tauri/icons) redrawn: a request leaves the dot and travels. The tile keeps the
  // icon's own colours in light and dark mode. `glyph` drops the dark tile and takes the theme's
  // colours: at title bar size the arrow on a dark tile is hard to see. Decorative: the name next to
  // it carries the meaning.
  let { size = 20, glyph = false }: { size?: number; glyph?: boolean } = $props();
</script>

{#if glyph}
  <svg class="app-mark" width={size} height={size} viewBox="0 0 512 512" aria-hidden="true">
    <path d="M96 256h290m-120-120 120 120-120 120" fill="none" stroke-width="56" stroke-linecap="round" stroke-linejoin="round" style="stroke: var(--action)" />
    <circle cx="96" cy="256" r="42" style="fill: var(--ink)" />
  </svg>
{:else}
  <svg class="app-mark" width={size} height={size} viewBox="0 0 512 512" aria-hidden="true">
    <rect x="50" y="50" width="412" height="412" rx="96" fill="#14171c" />
    <path d="M150 256h190m-70-80 80 80-80 80" fill="none" stroke="#3d5fe8" stroke-width="40" stroke-linecap="round" stroke-linejoin="round" />
    <circle cx="150" cy="256" r="28" fill="#eceef1" />
  </svg>
{/if}

<style>
  .app-mark {
    flex: 0 0 auto;
  }
</style>
