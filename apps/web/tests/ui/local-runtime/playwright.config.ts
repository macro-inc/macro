import { fileURLToPath } from 'node:url';
import { defineConfig } from '@playwright/test';

const webDirectory = fileURLToPath(new URL('../../../', import.meta.url));
const port = process.env.LOCAL_RUNTIME_BROWSER_PORT ?? '3098';
export default defineConfig({
  testDir: fileURLToPath(new URL('.', import.meta.url)),
  testMatch: '*.browser.e2e.ts',
  timeout: 60_000,
  // The first page load compiles the app's stylesheet and modules.
  expect: { timeout: 15_000 },
  forbidOnly: !!process.env.CI,
  // A cold dev server can reload once while it optimizes dependencies.
  retries: process.env.CI ? 1 : 0,
  reporter: process.env.PLAYWRIGHT_JUNIT_DIR
    ? [
        ['list'],
        ['github'],
        [
          'junit',
          {
            outputFile: `${process.env.PLAYWRIGHT_JUNIT_DIR}/local-runtime.xml`,
          },
        ],
      ]
    : process.env.CI
      ? [['list'], ['github']]
      : 'line',
  use: {
    baseURL: `http://localhost:${port}`,
    headless: true,
    viewport: { width: 1280, height: 800 },
    contextOptions: { reducedMotion: 'reduce' },
    trace: 'retain-on-failure',
    launchOptions: {
      executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH,
    },
  },
  webServer: {
    command: `MACRO_DEV_HTTPS=false bunx vite --config tests/ui/local-runtime/vite.config.ts --port ${port} --strictPort`,
    cwd: webDirectory,
    url: `http://localhost:${port}/app/`,
    reuseExistingServer: false,
    timeout: 120_000,
  },
});
