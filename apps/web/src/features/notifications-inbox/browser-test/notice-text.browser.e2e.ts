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
const notice = (page: Page) =>
  page.locator('[data-macro-toast]:not([data-closed])', {
    hasText: 'Marked as done',
  });

test.describe('desktop', () => {
  test.use({ viewport: { width: 1100, height: 900 } });

  test('a click, right-click or drag on a notice’s text leaves the list with the keyboard, and the notice still closes', async ({
    page,
  }) => {
    await openInbox(page);
    await list(page).focus();
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('ArrowDown');
    await expect.poll(() => focusedRow(page)).toBe('dm-ana');
    await page.keyboard.press('e');
    await expect.poll(() => focusedRow(page)).toBe('dm-leo');

    const text = notice(page).getByText('Marked as done');
    await text.click();
    await expect(list(page)).toBeFocused();
    await text.click({ button: 'right' });
    await expect(list(page)).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await expect.poll(() => focusedRow(page)).toBe('dm-mara');

    // A press on the text released off the notice.
    const box = await text.boundingBox();
    if (!box) throw new Error('the notice’s text has no box');
    await page.mouse.move(box.x + 4, box.y + box.height / 2);
    await page.mouse.down();
    await page.mouse.move(20, 450, { steps: 5 });
    await page.mouse.up();
    await expect(list(page)).toBeFocused();
    await expect(notice(page)).toHaveCount(0, { timeout: 10_000 });
  });
});
