import { devices, expect, test } from '@playwright/test';

/** A split command in the phone sheet is one tile whose menu leads with it. */

test.use({ ...devices['iPhone 13'], defaultBrowserType: undefined });

test('a split command is one tile, its menu led by the command', async ({
  page,
}) => {
  await page.goto('/sheet.html');
  const tile = page.getByTestId('pptx-new-slide');
  await expect(tile).toBeVisible();
  // One tile for New slide, not a button and a separate ▾ tile.
  await expect(page.getByRole('button', { name: /New slide/ })).toHaveCount(1);
  const box = await tile.boundingBox();
  expect(box?.height ?? 0).toBeGreaterThanOrEqual(44);

  await tile.tap();
  const menu = page.getByTestId('pptx-new-slide-layout');
  await expect(menu).toBeVisible();
  const rows = menu.getByRole('menuitem');
  await expect(rows.first()).toHaveAttribute(
    'data-testid',
    'pptx-new-slide-default'
  );
  await expect(menu.getByRole('separator')).toHaveCount(1);
  await page.getByTestId('pptx-new-slide-default').tap();
  await expect(menu).toBeHidden();
  expect(await page.evaluate(() => window.sheetRuns)).toEqual(['new slide']);

  await tile.tap();
  await menu.getByRole('menuitem', { name: 'Title and Content' }).tap();
  expect(await page.evaluate(() => window.sheetRuns)).toEqual([
    'new slide',
    'layout: Title and Content',
  ]);
});
