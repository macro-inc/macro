import { fileURLToPath } from 'node:url';
import { defineConfig } from '@playwright/test';

export default defineConfig({
  testDir: '.',
  testMatch: '*.browser.e2e.ts',
  timeout: 30_000,
  use: {
    baseURL: 'http://127.0.0.1:3031',
    locale: 'en-US',
    viewport: { width: 1440, height: 900 },
    trace: 'retain-on-failure',
  },
  webServer: {
    cwd: fileURLToPath(new URL('../../../../', import.meta.url)),
    command:
      'bun --bun vite --config src/features/block-artifact/browser-test/vite.config.ts',
    url: 'http://127.0.0.1:3031',
    reuseExistingServer: !process.env.CI,
  },
});
