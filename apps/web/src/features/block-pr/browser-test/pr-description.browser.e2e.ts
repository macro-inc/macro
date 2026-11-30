import { readFileSync } from 'node:fs';
import { expect, test } from '@playwright/test';

const SCREENSHOT_DIR = process.env.PR_COMMENTS_SCREENSHOT_DIR;
const PNG = readFileSync(
  new URL('./proof/pr-10682-after-collapsed.png', import.meta.url)
);

test('images in a PR description table render as images, like GitHub', async ({
  page,
  context,
}, testInfo) => {
  await context.route('**/*', async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    if (url.pathname.endsWith('/proxy') && url.searchParams.has('url')) {
      // The image proxy, answering for any remote image.
      await route.fulfill({
        status: 200,
        contentType: 'image/png',
        headers: {
          'access-control-allow-origin': request.headers().origin ?? '*',
          'access-control-allow-credentials': 'true',
          'cross-origin-resource-policy': 'cross-origin',
        },
        body: PNG,
      });
    } else if (url.hostname === 'localhost') await route.continue();
    else await route.fulfill({ status: 404, body: '' });
  });
  await page.routeWebSocket('**/*', (socket) => socket.close());
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await page.goto('/src/features/block-pr/browser-test/pr-description.html');

  const table = page.locator('main table');
  await expect(table).toBeVisible({ timeout: 60_000 });

  // An image alone in its cell is an image, Markdown or <img>.
  const shots = table.locator('img');
  await expect(shots).toHaveCount(2);
  for (const shot of await shots.all()) {
    await expect(shot).toBeVisible();
    expect(
      await shot.evaluate(
        (image) => image instanceof HTMLImageElement && image.naturalWidth
      )
    ).toBeGreaterThan(0);
  }
  await expect(table.getByRole('link', { name: 'open 360' })).toHaveCount(0);

  // A link among other text stays a link.
  await expect(table.getByRole('link', { name: 'notes' })).toBeVisible();

  if (SCREENSHOT_DIR) {
    await page.screenshot({
      path: `${SCREENSHOT_DIR}/pr-description-${testInfo.project.name}.png`,
      fullPage: true,
    });
  }
  expect(errors).toEqual([]);
});
