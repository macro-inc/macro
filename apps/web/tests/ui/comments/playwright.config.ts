import { fileURLToPath } from 'node:url';
import { defineConfig } from '@playwright/test';

const webDirectory = fileURLToPath(new URL('../../../', import.meta.url));
const port = process.env.COMMENTS_TEST_PORT ?? '3529';
export default defineConfig({
  testDir: fileURLToPath(new URL('.', import.meta.url)),
  testMatch: '*.browser.e2e.ts',
  outputDir: fileURLToPath(new URL('./test-results', import.meta.url)),
  workers: 1,
  timeout: 60_000,
  forbidOnly: !!process.env.CI,
  reporter: process.env.PLAYWRIGHT_JUNIT_DIR
    ? [
        ['list'],
        ['github'],
        [
          'junit',
          { outputFile: `${process.env.PLAYWRIGHT_JUNIT_DIR}/comments.xml` },
        ],
      ]
    : process.env.CI
      ? [['list'], ['github']]
      : 'line',
  use: {
    baseURL: `http://localhost:${port}`,
    headless: true,
    viewport: { width: 1280, height: 900 },
    trace: 'retain-on-failure',
    launchOptions: {
      executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH,
    },
  },
  webServer: {
    command: `MACRO_DEV_HTTPS=false bunx vite --config tests/ui/comments/vite.config.ts --port ${port} --strictPort`,
    cwd: webDirectory,
    url: `http://localhost:${port}/app/`,
    reuseExistingServer: false,
    timeout: 120_000,
  },
});
