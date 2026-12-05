import { fileURLToPath } from 'node:url';
import { defineConfig, devices } from '@playwright/test';

const webDirectory = fileURLToPath(new URL('../../../../../', import.meta.url));
const port = process.env.AGENTS_TEAMMATES_BROWSER_PORT ?? '3088';

export default defineConfig({
  testDir: '.',
  testMatch: '*.browser.e2e.ts',
  workers: 1,
  timeout: 60_000,
  // The first page waits for Vite to optimize the app's dependencies.
  expect: { timeout: 15_000 },
  use: {
    baseURL: `http://localhost:${port}`,
    headless: true,
    launchOptions: {
      executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH,
    },
  },
  // Phones show the section in the Agents drawer; tests tagged @phone run
  // there too.
  projects: [
    { name: 'desktop', use: { viewport: { width: 1440, height: 800 } } },
    {
      name: 'phone',
      grep: /@phone/,
      use: {
        ...devices['iPhone 13'],
        defaultBrowserType: 'chromium',
        browserName: 'chromium',
      },
    },
  ],
  webServer: {
    command: `MACRO_DEV_HTTPS=false bunx vite --config src/features/agents-view/browser-test/teammate-agents/vite.config.ts --port ${port} --strictPort`,
    cwd: webDirectory,
    url: `http://localhost:${port}/app/`,
    reuseExistingServer: false,
    timeout: 120_000,
  },
});
