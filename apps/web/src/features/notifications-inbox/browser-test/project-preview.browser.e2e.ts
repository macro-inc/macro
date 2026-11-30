import { expect, test } from '@playwright/test';
import { stayLocal } from './stay-local';

const PAGE =
  '/src/features/notifications-inbox/browser-test/notifications-view.html?project';

const ROW_ID = 'project-comment';

test.describe('desktop', () => {
  test.use({ viewport: { width: 1100, height: 900 } });

  test('a project comment previews in Notifications and is marked seen', async ({
    page,
  }) => {
    await stayLocal(page);
    await page.goto(PAGE);
    const row = page.locator(`#${ROW_ID}`);
    // The first load pre-bundles the app's dependencies.
    await row.scrollIntoViewIfNeeded({ timeout: 180_000 });
    await expect(row).toBeVisible();

    await row.click();

    await expect
      .poll(() => page.evaluate(() => window.__inboxShown.at(-1)?.row))
      .toBe(ROW_ID);
    await expect
      .poll(() => page.evaluate(() => window.__inboxSeen))
      .toEqual([ROW_ID]);
    expect(await page.evaluate(() => window.__inboxOpened)).toEqual([]);
  });
});
