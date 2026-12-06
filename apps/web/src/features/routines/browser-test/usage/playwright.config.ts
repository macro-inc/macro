import { fileURLToPath } from 'node:url';
import { defineConfig, devices } from '@playwright/test';

const directory = fileURLToPath(new URL('.', import.meta.url));
const WEB_DIRECTORY = fileURLToPath(
  new URL('../../../../../', import.meta.url)
);
const PORT = process.env.ROUTINE_USAGE_BROWSER_PORT ?? '3077';
export default defineConfig({
  testDir: directory,
  testMatch: '*.browser.e2e.ts',
  outputDir: `${directory}/test-results`,
  workers: 1,
  // The first page load on a fresh checkout pre-bundles the app's dependencies.
  timeout: 240_000,
  // The fixture's first queries wait on the dev server's cold modules.
  expect: { timeout: 20_000 },
  use: {
    baseURL: `http://localhost:${PORT}`,
    headless: true,
    trace: 'retain-on-failure',
    contextOptions: { reducedMotion: 'reduce' },
    launchOptions: {
      executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH,
      // The spec answers for the services' origins; Chromium does not route
      // CORS preflights, so skip them rather than script them.
      args: ['--disable-web-security'],
    },
  },
  webServer: {
    // No development proxy: every service call leaves for its own origin,
    // which the spec answers, so nothing reaches a real backend.
    command: `MACRO_DEV_HTTPS=false MACRO_DEV_PROXY=false bunx vite --config src/features/routines/browser-test/usage/vite.config.ts --port ${PORT} --strictPort`,
    cwd: WEB_DIRECTORY,
    url: `http://localhost:${PORT}/app/`,
    reuseExistingServer: false,
    timeout: 90_000,
  },
  projects: [
    {
      name: 'desktop',
      use: {
        ...devices['Desktop Chrome'],
        viewport: { width: 1440, height: 900 },
      },
    },
    {
      name: 'phone',
      use: {
        ...devices['iPhone 13'],
        viewport: { width: 390, height: 844 },
        defaultBrowserType: 'chromium',
      },
    },
  ],
});
