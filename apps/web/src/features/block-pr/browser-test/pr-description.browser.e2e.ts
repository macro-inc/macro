import { expect, test } from '@playwright/test';

const SCREENSHOT_DIR = process.env.PR_COMMENTS_SCREENSHOT_DIR;

/** A stand-in for a screenshot: a box labelled with its file name. */
function stubScreenshot(source: string): string {
  const name = source.split('/').pop() ?? 'image';
  return `<svg xmlns="http://www.w3.org/2000/svg" width="320" height="200"><rect width="100%" height="100%" rx="12" fill="#2f6fde"/><text x="50%" y="50%" fill="white" font-family="sans-serif" font-size="22" text-anchor="middle" dominant-baseline="middle">${name}</text></svg>`;
}

test('images in a PR description render as images, like GitHub', async ({
  page,
  context,
}, testInfo) => {
  await context.route('**/*', async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    const source = url.searchParams.get('url');
    if (url.pathname.endsWith('/proxy') && source) {
      // The image proxy: a labelled box per screenshot.
      await route.fulfill({
        status: 200,
        contentType: 'image/svg+xml',
        headers: {
          'access-control-allow-origin': request.headers().origin ?? '*',
          'access-control-allow-credentials': 'true',
          'cross-origin-resource-policy': 'cross-origin',
        },
        body: stubScreenshot(source),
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

  // Alone, as <img>, linked, and side by side: each cell shows its images.
  const cellImages = table.locator('img');
  await expect(cellImages).toHaveCount(5);
  const description = page.locator('main');
  const images = description.locator('img');
  await expect(images).toHaveCount(6);
  for (const image of await images.all()) {
    await image.scrollIntoViewIfNeeded();
    await expect(image).toBeVisible();
    expect(
      await image.evaluate(
        (element) => element instanceof HTMLImageElement && element.naturalWidth
      )
    ).toBeGreaterThan(0);
  }

  // No image is left as a link or as stray Markdown.
  for (const name of [
    'open 360',
    'open 320',
    'open 800',
    'side 360',
    'side 320',
  ]) {
    await expect(table.getByRole('link', { name })).toHaveCount(0);
  }
  await expect(description).not.toContainText('](');
  // The caption before an image keeps its text.
  await expect(description).toContainText('After, phone:');
  // A link among other text stays a link.
  await expect(table.getByRole('link', { name: 'notes' })).toBeVisible();

  if (SCREENSHOT_DIR) {
    // Phones scroll a wide table; show its image column.
    await table.evaluate((element) => {
      const scroller = element.closest('.overflow-x-auto');
      if (scroller) scroller.scrollLeft = scroller.scrollWidth;
    });
    // The app's styles fix the page to the viewport; grow it to the whole
    // description so the screenshot shows every row.
    const viewport = page.viewportSize();
    const height = await description.evaluate(
      (element) => element.scrollHeight
    );
    if (viewport) await page.setViewportSize({ ...viewport, height });
    await page.screenshot({
      path: `${SCREENSHOT_DIR}/pr-description-${testInfo.project.name}.png`,
      fullPage: true,
    });
  }
  expect(errors).toEqual([]);
});
