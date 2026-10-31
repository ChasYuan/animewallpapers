import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { readReleaseInfo } from './scripts/release-info.mjs';

export default defineConfig({
  plugins: [svelte()],
  define: { __APP_INFO__: JSON.stringify(readReleaseInfo()) },
  server: { port: 1420, strictPort: true, host: '127.0.0.1', watch: { ignored: ['**/.tools/**'] } },
  clearScreen: false,
});
