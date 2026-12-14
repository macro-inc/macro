import { fileURLToPath } from 'node:url';
import { defineConfig, devices } from '@playwright/test';

const directory = fileURLToPath(new URL('.', import.meta.url));
const webDirectory = fileURLToPath(new URL('../../../', import.meta.url));
const externalBaseURL = process.env.PPTX_BROWSER_BASE_URL;
// Another checkout's fixture on the same port would be reused silently, so a
// second worktree picks its own (the Vite config reads the same variable).
const port = process.env.PPTX_BROWSER_PORT ?? '3018';

export default defineConfig({
  testDir: directory,
  testMatch: '*.browser.e2e.ts',
  globalSetup: './wasm-check.ts',
  outputDir: `${directory}/test-results`,
  timeout: 90_000,
  expect: { timeout: 20_000 },
  fullyParallel: false,
  workers: 1,
  reporter: process.env.PLAYWRIGHT_JUNIT_DIR
    ? [
        ['line'],
        [
          'junit',
          { outputFile: `${process.env.PLAYWRIGHT_JUNIT_DIR}/pptx.xml` },
        ],
      ]
    : 'line',
  use: {
    baseURL: externalBaseURL ?? `http://127.0.0.1:${port}`,
    trace: 'retain-on-failure',
    screenshot: 'only-on-failure',
    acceptDownloads: true,
  },
  webServer: externalBaseURL
    ? undefined
    : {
        command: 'bunx vite --config tests/engines/pptx/vite.config.ts',
        cwd: webDirectory,
        url: `http://127.0.0.1:${port}`,
        reuseExistingServer: true,
        timeout: 90_000,
      },
  projects: [
    {
      name: 'chromium',
      use: {
        ...devices['Desktop Chrome'],
        // Chromium itself in its new headless mode, not the headless shell,
        // which can't resize a window that has gone full screen (Present).
        channel: 'chromium',
        viewport: { width: 1440, height: 900 },
        launchOptions: {
          executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH,
        },
      },
    },
  ],
});
