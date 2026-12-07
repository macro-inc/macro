import { fileURLToPath } from 'node:url';
import { defineConfig, devices } from '@playwright/test';

const directory = fileURLToPath(new URL('.', import.meta.url));
const webDirectory = fileURLToPath(new URL('../../../../../', import.meta.url));
const port = Number(process.env.STACKED_SHEETS_BROWSER_PORT ?? 3098);
export default defineConfig({
  testDir: directory,
  testMatch: '*.browser.e2e.ts',
  outputDir: `${directory}/test-results`,
  timeout: 45_000,
  fullyParallel: true,
  use: {
    baseURL: `http://127.0.0.1:${port}`,
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
    launchOptions: {
      executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH,
    },
  },
  webServer: {
    command: `bunx vite --config src/components/app/mobile/browser-test/vite.config.ts --port ${port}`,
    cwd: webDirectory,
    url: `http://127.0.0.1:${port}`,
    reuseExistingServer: false,
    timeout: 120_000,
  },
  projects: [
    {
      name: 'phone',
      use: { ...devices['iPhone 13'], defaultBrowserType: 'chromium' },
    },
    {
      // The swipe rows' reflow is a WebKit layout bug: Chromium never had it.
      // Its launch options drop the Chromium executable override above.
      name: 'phone-webkit',
      testMatch: 'swipe-row-reflow.browser.e2e.ts',
      use: { ...devices['iPhone 13'], launchOptions: {} },
    },
    {
      name: 'tablet',
      testMatch: 'row-press.browser.e2e.ts',
      use: { ...devices['iPad Pro 11'], defaultBrowserType: 'chromium' },
    },
  ],
});
