// Vite config for the development preview (preview/settings.html); not used by the build.
import { resolve } from 'node:path';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';

export default defineConfig({
  root: resolve(import.meta.dirname, '..'),
  plugins: [svelte()],
  clearScreen: false,
  server: {
    port: 5174,
    strictPort: true,
    host: '127.0.0.1',
    // The preview reads the schema from the repository root.
    fs: { allow: [resolve(import.meta.dirname, '../..')] },
  },
});
