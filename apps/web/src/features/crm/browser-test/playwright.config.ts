import { fileURLToPath } from 'node:url';
import { defineConfig } from '@playwright/test';

const webDirectory = fileURLToPath(new URL('../../../../', import.meta.url));
const port = process.env.CRM_PIPELINE_TEST_PORT ?? '3047';
export default defineConfig({
  testDir: fileURLToPath(new URL('.', import.meta.url)),
  testMatch: '**/crm/browser-test/*.browser.e2e.ts',
  workers: 1,
  timeout: 60_000,
  globalSetup: fileURLToPath(new URL('./warm-up.ts', import.meta.url)),
  use: {
    baseURL: `http://localhost:${port}`,
    headless: true,
    viewport: { width: 1280, height: 800 },
    launchOptions: {
      executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH,
    },
  },
  webServer: {
    // The board fixture runs the database-sql wasm engine, which is gitignored
    // and built by `just`, not by Vite.
    command: `just ensure-database-sql-wasm && MACRO_DEV_HTTPS=false bunx vite --port ${port} --strictPort`,
    cwd: webDirectory,
    url: `http://localhost:${port}/app/`,
    reuseExistingServer: false,
    timeout: 180_000,
  },
});
