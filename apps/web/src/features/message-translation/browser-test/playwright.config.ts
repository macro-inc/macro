import { fileURLToPath } from 'node:url';
import { defineConfig, devices } from '@playwright/test';

const DIRECTORY = fileURLToPath(new URL('.', import.meta.url));
const WEB_DIRECTORY = fileURLToPath(new URL('../../../../', import.meta.url));
const PORT = Number(process.env.TRANSLATION_BROWSER_PORT ?? 3217);
export default defineConfig({
  testDir: DIRECTORY,
  testMatch: '*.browser.e2e.ts',
  outputDir: '/tmp/message-translation-browser-results',
  workers: 1,
  timeout: 60_000,
  reporter: 'line',
  use: {
    baseURL: `http://127.0.0.1:${PORT}`,
    launchOptions: {
      executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH,
    },
    screenshot: 'only-on-failure',
  },
  webServer: {
    command: `bunx vite --config src/features/message-translation/browser-test/vite.config.ts --port ${PORT}`,
    cwd: WEB_DIRECTORY,
    url: `http://127.0.0.1:${PORT}`,
    reuseExistingServer: false,
  },
  projects: [
    { name: 'desktop', use: { ...devices['Desktop Chrome'] } },
    {
      name: 'phone',
      use: { ...devices['iPhone 13'], browserName: 'chromium' },
    },
  ],
});
