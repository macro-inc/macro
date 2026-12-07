import { fileURLToPath } from 'node:url';
import { defineConfig } from '@playwright/test';

const webDirectory = fileURLToPath(new URL('../../../../', import.meta.url));
const port = process.env.DRIVE_BROWSER_PORT ?? '3054';

export default defineConfig({
  testDir: '.',
  testMatch: '*.browser.e2e.ts',
  workers: 1,
  timeout: 60000,
  use: {
    baseURL: `http://127.0.0.1:${port}`,
    headless: true,
  },
  projects: [
    {
      name: 'chromium',
      use: {
        browserName: 'chromium',
        launchOptions: {
          executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH,
        },
      },
    },
    {
      // Touch scrolling in WebKit, the iOS app's engine. Needs
      // `bunx playwright install webkit`, or a WebKit build named by
      // PLAYWRIGHT_WEBKIT_EXECUTABLE_PATH. Skip it with `--project chromium`.
      name: 'phone-webkit',
      testMatch: 'drive-mobile-scroll.browser.e2e.ts',
      use: {
        browserName: 'webkit',
        launchOptions: {
          executablePath: process.env.PLAYWRIGHT_WEBKIT_EXECUTABLE_PATH,
        },
      },
    },
  ],
  webServer: {
    command: `MACRO_DEV_HTTPS=false bunx vite --config src/features/drive-view/browser-test/vite.config.ts --host 127.0.0.1 --port ${port} --strictPort`,
    cwd: webDirectory,
    url: `http://127.0.0.1:${port}/src/features/drive-view/browser-test/drive-redesign.html`,
    reuseExistingServer: false,
    timeout: 60000,
  },
});
