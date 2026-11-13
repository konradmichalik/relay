<script lang="ts">
  // The app icon (src-tauri/icons) redrawn: a request leaves the dot and travels. The colours are
  // the icon's own, so the mark looks the same in light and dark mode. Decorative: the name next to
  // it carries the meaning.
  let { size = 20 }: { size?: number } = $props();
</script>

<svg class="app-mark" width={size} height={size} viewBox="0 0 512 512" aria-hidden="true">
  <rect x="50" y="50" width="412" height="412" rx="96" fill="#14171c" />
  <path d="M150 256h190m-70-80 80 80-80 80" fill="none" stroke="#3d5fe8" stroke-width="40" stroke-linecap="round" stroke-linejoin="round" />
  <circle cx="150" cy="256" r="28" fill="#eceef1" />
</svg>

<style>
  .app-mark {
    flex: 0 0 auto;
  }
</style>
