import { expect, type Page, test } from '@playwright/test';

async function open(page: Page) {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto('/src/features/crm/browser-test/sort.html');
  await expect(
    page.getByRole('gridcell', { name: 'Open Account 1000' })
  ).toBeVisible({ timeout: 30000 });
}

test.afterEach(async ({ page }) => {
  await page.unrouteAll({ behavior: 'ignoreErrors' });
});

test('sorting keeps the current rows on screen until the sorted rows arrive', async ({
  page,
}) => {
  await open(page);
  // Record every moment the records skeleton is in the page from here on.
  await page.evaluate(() => {
    const seen: number[] = [];
    (window as unknown as { skeletonSeen: number[] }).skeletonSeen = seen;
    new MutationObserver(() => {
      if (document.querySelector('[aria-label="Loading records"]'))
        seen.push(performance.now());
    }).observe(document.body, { childList: true, subtree: true });
  });
  const reads = Number(await page.getByLabel('Row reads').textContent());
  await page
    .getByRole('columnheader', { name: 'Name', exact: true })
    .press('Shift+F10');
  await page.getByRole('menuitem', { name: 'Sort ascending' }).click();
  // The sorted read has started, and the unsorted rows are still drawn.
  await expect
    .poll(async () => Number(await page.getByLabel('Row reads').textContent()))
    .toBeGreaterThan(reads);
  await expect(
    page.getByRole('gridcell', { name: 'Open Account 1000' })
  ).toBeVisible();
  await expect(
    page.getByRole('progressbar', { name: 'Applying view' })
  ).toBeVisible();
  await expect(
    page.getByRole('gridcell', { name: 'Open Account 0001' })
  ).toBeVisible({
    timeout: 30000,
  });
  await expect(
    page.getByRole('gridcell', { name: 'Open Account 1000' })
  ).toHaveCount(0);
  await expect(
    page.getByRole('progressbar', { name: 'Applying view' })
  ).toHaveCount(0);
  await expect(page.getByLabel('View sort')).toHaveText(
    '[{"column":"00000000-0000-0000-0000-000000000004","direction":"ascending"}]'
  );
  expect(
    await page.evaluate(
      () =>
        (window as unknown as { skeletonSeen: number[] }).skeletonSeen.length
    )
  ).toBe(0);
});
