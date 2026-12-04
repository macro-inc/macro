import { chromium, type FullConfig } from '@playwright/test';

/**
 * Loads the board fixture once before the tests, so the dev server builds its
 * modules (thousands, on a cold start) before any test's clock runs. A board
 * that never renders is left to the tests, which fail with a trace.
 */
export default async function warmUp(config: FullConfig) {
  const baseURL = config.projects[0]?.use.baseURL;
  if (!baseURL) return;
  const browser = await chromium.launch({
    executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH,
  });
  try {
    const page = await browser.newPage();
    await page.routeWebSocket('**', (socket) => socket.close());
    await page.route('https://**', (route) => route.abort());
    await page.route('**/__macro_dev/**', (route) => route.abort());
    await page.goto(`${baseURL}/src/features/crm/browser-test/board.html`, {
      timeout: 120_000,
    });
    await page
      .locator('[data-kanban-card]')
      .first()
      .waitFor({ timeout: 120_000 });
  } catch (error) {
    console.warn(
      `The CRM board fixture didn't render while warming up: ${error}`
    );
  } finally {
    await browser.close();
  }
}
