import { fileURLToPath } from 'node:url';
import { defineConfig } from '@playwright/test';

const port = process.env.CHANNEL_FIND_TEST_PORT ?? '3077';
export default defineConfig({
  testDir: fileURLToPath(new URL('.', import.meta.url)),
  testMatch: '*.browser.e2e.ts',
  outputDir: fileURLToPath(new URL('./test-results', import.meta.url)),
  workers: 1,
  timeout: 600_000,
  reporter: 'line',
  use: {
    baseURL: `http://localhost:${port}`,
    viewport: { width: 1280, height: 860 },
    launchOptions: {
      executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH,
      // Heap figures for the memory budget, and a collection before reading them.
      args: ['--enable-precise-memory-info', '--js-flags=--expose-gc'],
    },
  },
  webServer: {
    command: `MACRO_DEV_HTTPS=false bunx vite --port ${port} --strictPort`,
    cwd: fileURLToPath(new URL('../../../../../', import.meta.url)),
    url: `http://localhost:${port}/app/`,
    reuseExistingServer: !!process.env.CHANNEL_FIND_REUSE_SERVER,
    timeout: 300_000,
  },
});
