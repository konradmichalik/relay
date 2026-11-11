import { svelte } from '@sveltejs/vite-plugin-svelte';
import { svelteTesting } from '@testing-library/svelte/vite';
import { defineConfig } from 'vitest/config';

// Tauri expects a fixed port and must see its own CLI output.
export default defineConfig({
  // svelteTesting resolves `svelte` to its browser build under vitest, so components mount in jsdom.
  plugins: [svelte(), svelteTesting()],
  clearScreen: false,
  server: {
    port: 1420,
    strictPort: true,
    watch: { ignored: ['**/src-tauri/**'] },
  },
  build: {
    target: 'safari16',
    outDir: 'dist',
  },
  test: {
    include: ['src/**/*.test.ts'],
  },
});
