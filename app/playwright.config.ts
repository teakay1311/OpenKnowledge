import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: './tests/visual',
  timeout: 60_000,
  fullyParallel: true,
  workers: 4,
  use: {
    baseURL: 'http://127.0.0.1:1420',
    deviceScaleFactor: 1,
    reducedMotion: 'reduce',
  },
  webServer: {
    command: 'VITE_HARNESS=1 pnpm vite --host 127.0.0.1 --port 1420',
    url: 'http://127.0.0.1:1420/harness.html',
    reuseExistingServer: !process.env.CI,
    timeout: 30_000,
  },
});
