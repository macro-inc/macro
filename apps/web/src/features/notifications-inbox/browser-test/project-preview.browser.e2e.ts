import { expect, test } from '@playwright/test';
import { stayLocal } from './stay-local';

const PAGE =
  '/src/features/notifications-inbox/browser-test/notifications-view.html?project';
const HELD_PAGE = `${PAGE}&project-held`;

const ROW_ID = 'project-comment';
const PROJECT_ID = '01a1899a-b629-7e50-8e65-079fca623856';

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

  test('a project already open in another pane is brought up, not shown twice', async ({
    page,
  }) => {
    await stayLocal(page);
    await page.goto(HELD_PAGE);
    const row = page.locator(`#${ROW_ID}`);
    await row.scrollIntoViewIfNeeded({ timeout: 180_000 });
    await expect(row).toBeVisible();

    await row.click();

    await expect
      .poll(() => page.evaluate(() => window.__inboxActivated))
      .toEqual([`block:initiative:${PROJECT_ID}`]);
    expect(await page.evaluate(() => window.__inboxShown)).toEqual([]);
    expect(await page.evaluate(() => window.__inboxOpened)).toEqual([]);
  });
});
