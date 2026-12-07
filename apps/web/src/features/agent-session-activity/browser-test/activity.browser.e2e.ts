import { expect, test } from '@playwright/test';

test('holds rows and section geometry until catch-up', async ({ page }) => {
  await page.goto('/');
  // On touch the floating panel is a sheet that starts closed.
  const show = page.getByRole('button', { name: 'Show details' });
  if (await show.isVisible()) await show.click();
  const list = page.locator('[data-agent-activity-list]');
  const below = page.locator('[data-below-section]');
  await expect(list.locator('[data-agent-activity-item]')).toHaveCount(12);
  // Measured from the list, since a touch sheet may still be sliding in.
  const gap = async () =>
    Math.round(
      ((await below.boundingBox())?.y ?? 0) -
        ((await list.boundingBox())?.y ?? 0)
    );
  const initial = await gap();
  const box = await list.boundingBox();
  expect(Math.round(box?.height ?? 0)).toBe(300);

  await list.hover();
  await page
    .getByRole('button', { name: 'Update document 3' })
    .evaluate((element) => (element as HTMLButtonElement).click());
  await expect(page.getByRole('button', { name: '1 new' })).toBeVisible();
  await expect(
    list.locator('[data-agent-activity-item]').first()
  ).toContainText('Document 12');
  await page.getByRole('button', { name: '1 new' }).click();
  await expect(
    list.locator('[data-agent-activity-item]').first()
  ).toContainText('Document 3');
  expect(await gap()).toBe(initial);
});

test('fits a short list and grows with it up to its cap', async ({ page }) => {
  await page.goto('/?rows=2');
  const show = page.getByRole('button', { name: 'Show details' });
  if (await show.isVisible()) await show.click();
  const list = page.locator('[data-agent-activity-list]');
  const items = list.locator('[data-agent-activity-item]');
  await expect(items).toHaveCount(2);
  const height = async () =>
    Math.round((await list.boundingBox())?.height ?? 0);
  const short = await height();
  expect(short).toBeGreaterThan(0);
  expect(short).toBeLessThan(300);

  await page
    .getByRole('button', { name: 'Add document' })
    .evaluate((element) => (element as HTMLButtonElement).click());
  await expect(items).toHaveCount(3);
  await expect.poll(height).toBeGreaterThan(short);

  for (let index = 0; index < 12; index++) {
    await page
      .getByRole('button', { name: 'Add document' })
      .evaluate((element) => (element as HTMLButtonElement).click());
  }
  await expect(items).toHaveCount(15);
  await expect.poll(height).toBe(300);
});
