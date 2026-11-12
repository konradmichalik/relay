import { svelte } from '@sveltejs/vite-plugin-svelte';
import { svelteTesting } from '@testing-library/svelte/vite';
import { defineConfig } from 'vitest/config';

// Tauri expects a fixed port and must see its own CLI output.
export default defineConfig({
  // svelteTesting resolves `svelte` to its browser build under vitest, so components mount in jsdom.
  plugins: [svelte(), svelteTesting()],
  // `@relay/lang-http` is a linked folder with its own node_modules; one copy of each keeps
  // CodeMirror's facets and Lezer's highlight tags identical between the app and the package.
  resolve: {
    dedupe: [
      '@codemirror/lang-javascript',
      '@codemirror/lang-json',
      '@codemirror/language',
      '@codemirror/state',
      '@codemirror/view',
      '@lezer/common',
      '@lezer/highlight',
      '@lezer/lr',
    ],
  },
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
