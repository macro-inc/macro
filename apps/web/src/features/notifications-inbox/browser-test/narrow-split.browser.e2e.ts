import { expect, type Page, test } from '@playwright/test';
import { stayLocal } from './stay-local';

const PAGE =
  '/src/features/notifications-inbox/browser-test/notifications-view.html';
// `NARROW_SPLIT_SCREENSHOT_DIR` saves each step's screenshot there.
const SCREENSHOTS = process.env.NARROW_SPLIT_SCREENSHOT_DIR;

async function openInbox(page: Page, width: number) {
  await page.setViewportSize({ width, height: 800 });
  await stayLocal(page);
  await page.goto(PAGE);
  const row = page.locator('#dm-leo');
  // The first load pre-bundles the app's dependencies.
  await row.waitFor({ timeout: 180_000 });
  return row;
}

async function shot(page: Page, name: string) {
  if (SCREENSHOTS)
    await page.screenshot({ path: `${SCREENSHOTS}/${name}.png` });
}

const preview = (page: Page) => page.locator('[data-preview-stand-in]');
const list = (page: Page) => page.getByRole('grid', { name: 'Notifications' });

test('a narrow split shows the list, then the preview with Back to it', async ({
  page,
}) => {
  const row = await openInbox(page, 600);
  await expect(list(page)).toBeVisible();
  await shot(page, 'narrow-list');

  await row.click();
  await expect(preview(page)).toBeVisible();
  await expect(list(page)).toBeHidden();
  await shot(page, 'narrow-preview');

  await page.getByRole('button', { name: 'Back' }).click();
  await expect(list(page)).toBeVisible();
  await expect(preview(page)).toBeHidden();
});

test("the rail's second press takes a narrow preview back to the list", async ({
  page,
}) => {
  const row = await openInbox(page, 600);
  expect(await page.evaluate(() => window.__pressRail())).toBe(false);

  await row.click();
  await expect(preview(page)).toBeVisible();
  expect(await page.evaluate(() => window.__pressRail())).toBe(true);
  await expect(list(page)).toBeVisible();
  await expect(preview(page)).toBeHidden();
  await shot(page, 'narrow-rail-press');
});

test('a wide split keeps the preview beside the list, and the rail press keeps it', async ({
  page,
}) => {
  const row = await openInbox(page, 1100);
  await row.click();
  await expect(preview(page)).toBeVisible();
  await expect(list(page)).toBeVisible();
  await expect(page.getByRole('button', { name: 'Back' })).toHaveCount(0);

  expect(await page.evaluate(() => window.__pressRail())).toBe(false);
  await expect(preview(page)).toBeVisible();
  await shot(page, 'wide-preview');

  // With the list hidden, the preview offers Show navigation, as Chat does.
  await page.getByRole('button', { name: 'Hide navigation' }).click();
  await expect(list(page)).toBeHidden();
  await page.getByRole('button', { name: 'Show navigation' }).click();
  await expect(list(page)).toBeVisible();
});
