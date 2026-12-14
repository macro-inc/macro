import { fileURLToPath } from 'node:url';
import { defineConfig, devices } from '@playwright/test';

const directory = fileURLToPath(new URL('.', import.meta.url));
const webDirectory = fileURLToPath(new URL('../../../', import.meta.url));
const port = Number(process.env.ONBOARDING_BROWSER_PORT ?? 3021);

export default defineConfig({
  testDir: directory,
  testMatch: '*.browser.e2e.ts',
  outputDir: `${directory}/test-results`,
  timeout: 60_000,
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  reporter: process.env.PLAYWRIGHT_JUNIT_DIR
    ? [
        ['list'],
        ['github'],
        [
          'junit',
          { outputFile: `${process.env.PLAYWRIGHT_JUNIT_DIR}/onboarding.xml` },
        ],
      ]
    : process.env.CI
      ? [['list'], ['github']]
      : 'line',
  use: {
    baseURL: `http://127.0.0.1:${port}`,
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
    // The handoff motion is covered by one explicit full-motion test.
    contextOptions: { reducedMotion: 'reduce' },
  },
  webServer: {
    command: `bunx vite --config tests/ui/onboarding/vite.config.ts --port ${port}`,
    cwd: webDirectory,
    url: `http://127.0.0.1:${port}`,
    reuseExistingServer: !process.env.CI,
    timeout: 120_000,
  },
  projects: [
    {
      name: 'chromium',
      use: {
        ...devices['Desktop Chrome'],
        viewport: { width: 1280, height: 900 },
        launchOptions: {
          executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH,
        },
      },
    },
  ],
});
