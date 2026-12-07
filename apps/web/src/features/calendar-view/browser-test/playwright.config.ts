import { fileURLToPath } from 'node:url';
import { defineConfig, devices } from '@playwright/test';
import { CALENDAR_HEADER_BROWSER_PORT } from './header/port';

const directory = fileURLToPath(new URL('.', import.meta.url));
const webDirectory = fileURLToPath(new URL('../../../../', import.meta.url));
const port = Number(process.env.CALENDAR_DETAILS_BROWSER_PORT ?? 3096);
export default defineConfig({
  testDir: directory,
  testMatch: '*.browser.e2e.ts',
  outputDir: `${directory}/test-results`,
  timeout: 45_000,
  fullyParallel: true,
  forbidOnly: !!process.env.CI,
  reporter: process.env.CI ? [['list'], ['github']] : 'list',
  use: {
    baseURL: `http://127.0.0.1:${port}`,
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
    contextOptions: { reducedMotion: 'reduce' },
  },
  webServer: [
    {
      command: `bunx vite --config src/features/calendar-view/browser-test/vite.config.ts --port ${port}`,
      cwd: webDirectory,
      url: `http://127.0.0.1:${port}`,
      reuseExistingServer: false,
      timeout: 120_000,
    },
    {
      command: `bunx vite --config src/features/calendar-view/browser-test/header/vite.config.ts --port ${CALENDAR_HEADER_BROWSER_PORT}`,
      cwd: webDirectory,
      url: `http://127.0.0.1:${CALENDAR_HEADER_BROWSER_PORT}`,
      reuseExistingServer: false,
      timeout: 120_000,
    },
  ],
  projects: [
    {
      name: 'desktop',
      use: {
        ...devices['Desktop Chrome'],
        launchOptions: {
          executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH,
        },
      },
    },
    {
      name: 'phone',
      // The header case is the desktop calendar's header.
      testIgnore: 'header/**',
      use: {
        ...devices['iPhone 13'],
        defaultBrowserType: 'chromium',
        launchOptions: {
          executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH,
        },
      },
    },
  ],
});
