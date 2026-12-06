import { fileURLToPath } from 'node:url';
import { defineConfig } from '@playwright/test';

const port = process.env.TAG_DRAG_TEST_PORT ?? '3500';
export default defineConfig({
  testDir: fileURLToPath(new URL('.', import.meta.url)),
  testMatch: '*.browser.e2e.ts',
  workers: 1,
  timeout: 120_000,
  use: {
    baseURL: `http://localhost:${port}`,
    launchOptions: {
      executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH,
    },
  },
  webServer: {
    // The fixtures answer every request themselves; a browser cache would
    // boot and sync on its own schedule and reset what the page has read.
    command: `MACRO_DEV_HTTPS=false VITE_DISABLE_BROWSER_TURSO_CACHE=true bunx vite --port ${port} --strictPort`,
    cwd: fileURLToPath(new URL('../../../../../', import.meta.url)),
    url: `http://localhost:${port}/app/`,
    reuseExistingServer: false,
    timeout: 60_000,
  },
});
