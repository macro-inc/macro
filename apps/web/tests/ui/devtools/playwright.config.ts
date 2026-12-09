import { fileURLToPath } from 'node:url';
import { defineConfig } from '@playwright/test';

const webDirectory = fileURLToPath(new URL('../../../', import.meta.url));
const port = process.env.DEVTOOLS_TEST_PORT ?? '3050';
export default defineConfig({
  testDir: fileURLToPath(new URL('.', import.meta.url)),
  // Each devtools tab keeps its specs in its own folder, beside its fixture.
  testMatch: '*/*.browser.e2e.ts',
  workers: 1,
  timeout: 60_000,
  // The first page load compiles the app's stylesheet and modules.
  expect: { timeout: 15_000 },
  forbidOnly: !!process.env.CI,
  reporter: process.env.CI ? [['list'], ['github']] : 'line',
  use: {
    baseURL: `http://localhost:${port}`,
    headless: true,
    viewport: { width: 1280, height: 800 },
    launchOptions: {
      executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH,
    },
  },
  webServer: {
    command: `MACRO_DEV_HTTPS=false bunx vite --config tests/ui/devtools/vite.config.ts --port ${port} --strictPort`,
    cwd: webDirectory,
    url: `http://localhost:${port}/app/`,
    reuseExistingServer: false,
    timeout: 120_000,
  },
});
