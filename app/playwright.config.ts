import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: './tests/visual',
  timeout: 180_000,
  retries: 0,
  workers: 1,
  use: {
    baseURL: 'http://127.0.0.1:1420',
    channel: 'chrome',
    deviceScaleFactor: 1,
  },
  webServer: {
    command: 'VITE_HARNESS=1 pnpm exec vite --host 127.0.0.1 --port 1420',
    port: 1420,
    reuseExistingServer: true,
    timeout: 30_000,
  },
});
