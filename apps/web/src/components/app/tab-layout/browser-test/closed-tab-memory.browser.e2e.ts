import { expect, type Page, test } from '@playwright/test';

const call = <T>(page: Page, run: string) =>
  page.evaluate(`window.tabsFixture.${run}`) as Promise<T>;

test("closing tabs frees their documents' DOM", async ({ page }) => {
  const errors: string[] = [];
  page.on('pageerror', (error) => errors.push(error.message));
  await page.goto('/');
  await expect(page.locator('[data-document]')).toHaveCount(1);

  await call(page, 'newTab()');
  await call(page, 'openDocument()');
  await call(page, 'newTab()');
  await call(page, 'openDocument()');
  await expect(page.locator('[data-document]')).toHaveCount(3);

  // Every document's mutation options run again while all three are mounted,
  // so each notifies the mutation cache with the others' readers subscribed.
  await call(page, 'bumpRevision()');

  await call(page, 'close(2)');
  await call(page, 'close(0)');
  await expect(page.locator('[data-document]')).toHaveCount(1);

  const cdp = await page.context().newCDPSession(page);
  await expect
    .poll(async () => {
      await cdp.send('HeapProfiler.collectGarbage');
      return call<number>(page, 'detachedDocuments()');
    })
    .toBe(0);
  expect(errors).toEqual([]);
});
