import { expect, type Page, test } from '@playwright/test';
import { stayLocal } from './stay-local';

const PAGE =
  '/src/features/notifications-inbox/browser-test/notifications-view.html';
const NOTICE = 'crm-sharing';

async function openInbox(page: Page) {
  await stayLocal(page);
  await page.goto(`${PAGE}?sharing`);
  // The first load pre-bundles the app's dependencies.
  await expect(page.locator(`#${NOTICE}`)).toBeVisible({ timeout: 180_000 });
}

const list = (page: Page) => page.getByRole('grid', { name: 'Notifications' });
const focusedRow = (page: Page) =>
  list(page).getAttribute('aria-activedescendant');
const opened = (page: Page) => page.evaluate(() => window.__inboxOpened);
const seen = (page: Page) => page.evaluate(() => window.__inboxSeen);

test.describe('desktop', () => {
  test.use({ viewport: { width: 1100, height: 900 } });

  test('a click on a CRM email sharing notice opens it and marks it read', async ({
    page,
  }) => {
    await openInbox(page);

    await page.locator(`#${NOTICE}`).click();

    await expect.poll(() => opened(page)).toEqual([NOTICE]);
    await expect.poll(() => seen(page)).toEqual([NOTICE]);
  });

  test('Enter on a CRM email sharing notice opens it and marks it read', async ({
    page,
  }) => {
    await openInbox(page);
    await list(page).focus();
    await page.keyboard.press('End');
    await expect.poll(() => focusedRow(page)).toBe(NOTICE);

    await page.keyboard.press('Enter');

    await expect.poll(() => opened(page)).toEqual([NOTICE]);
    await expect.poll(() => seen(page)).toEqual([NOTICE]);
  });

  test('Open on a CRM email sharing notice opens it and marks it read', async ({
    page,
  }) => {
    await openInbox(page);
    const notice = page.locator(`#${NOTICE}`);
    await notice.hover();

    await notice.getByRole('button', { name: 'Open' }).click();

    await expect.poll(() => opened(page)).toEqual([NOTICE]);
    await expect.poll(() => seen(page)).toEqual([NOTICE]);
  });
});
