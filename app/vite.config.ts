import { defineConfig } from 'vite';
import { svelte } from '@sveltejs/vite-plugin-svelte';
import { resolve } from 'node:path';

export default defineConfig(({ command }) => {
  const isServe = command === 'serve';
  const input: Record<string, string> = {
    main: resolve(__dirname, 'index.html'),
    settings: resolve(__dirname, 'settings.html'),
  };

  if (isServe && process.env.VITE_HARNESS === '1') {
    input.harness = resolve(__dirname, 'harness.html');
  }

  return {
    plugins: [svelte()],
    clearScreen: false,
    server: {
      port: 1420,
      strictPort: true,
    },
    build: {
      target: ['es2022', 'safari15'],
      rollupOptions: {
        input,
      },
    },
    resolve: {
      conditions: ['browser'],
    },
  };
});
