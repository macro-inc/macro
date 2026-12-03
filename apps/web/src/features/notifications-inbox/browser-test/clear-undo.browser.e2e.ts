import { expect, type Page, test } from '@playwright/test';
import { stayLocal } from './stay-local';

const PAGE =
  '/src/features/notifications-inbox/browser-test/notifications-view.html';

async function openInbox(page: Page) {
  await stayLocal(page);
  await page.goto(`${PAGE}?notices`);
  // The first load pre-bundles the app's dependencies.
  await expect(page.locator('#dm-ana')).toBeVisible({ timeout: 180_000 });
}

const list = (page: Page) => page.getByRole('grid', { name: 'Notifications' });
const focusedRow = (page: Page) =>
  list(page).getAttribute('aria-activedescendant');

/** From the list, clear every message by kind from the header's menu. */
async function clearMessages(page: Page) {
  await list(page).focus();
  await page.keyboard.press('ArrowDown');
  await expect.poll(() => focusedRow(page)).toBe('dm-stack');
  await page.getByRole('button', { name: 'Clear notifications' }).click();
  await page.getByRole('menuitem', { name: 'Messages' }).click();
  await expect(page.locator('#dm-ana')).toBeHidden();
}

test.describe('desktop', () => {
  test.use({ viewport: { width: 1100, height: 900 } });

  test('after Undo on a clear’s notice, the list has the keyboard again', async ({
    page,
  }) => {
    await openInbox(page);
    await clearMessages(page);

    await page.getByRole('button', { name: 'Undo', exact: true }).click();
    await expect(page.locator('#dm-ana')).toBeVisible();
    await expect(list(page)).toBeFocused();
    const before = await focusedRow(page);
    await page.keyboard.press('ArrowDown');
    await expect.poll(() => focusedRow(page)).not.toBe(before);
  });

  test('after Undo is pressed from the keyboard on a clear’s notice, the list has the keyboard again', async ({
    page,
  }) => {
    await openInbox(page);
    await clearMessages(page);

    const undo = page.getByRole('button', { name: 'Undo', exact: true });
    await undo.focus();
    await page.keyboard.press('Enter');
    await expect(page.locator('#dm-ana')).toBeVisible();
    await expect(list(page)).toBeFocused();
  });

  test('after Ctrl+Z on a clear, the list has the keyboard again', async ({
    page,
  }) => {
    await openInbox(page);
    await clearMessages(page);

    await page.keyboard.press('ControlOrMeta+z');
    await expect(page.locator('#dm-ana')).toBeVisible();
    await expect(list(page)).toBeFocused();
  });

  test('an undo from outside the list leaves the keyboard where it went', async ({
    page,
  }) => {
    await openInbox(page);
    await clearMessages(page);

    const elsewhere = page.getByRole('button', { name: 'Undo last done' });
    await elsewhere.click();
    await expect(page.locator('#dm-ana')).toBeVisible();
    await expect(elsewhere).toBeFocused();
  });
});
