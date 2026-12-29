import { svelte } from '@sveltejs/vite-plugin-svelte';
import { defineConfig } from 'vite';
export default defineConfig({ plugins: [svelte()], clearScreen: false, server: { port: 5199, strictPort: true, watch: { ignored: ['**/target/**', '**/src-tauri/**', '**/engine/**'] } }, build: { target: 'chrome120' } });
