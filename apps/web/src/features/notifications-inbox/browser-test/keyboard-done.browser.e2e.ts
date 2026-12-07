import { expect, type Page, test } from '@playwright/test';
import { stayLocal } from './stay-local';

const PAGE =
  '/src/features/notifications-inbox/browser-test/notifications-view.html';

async function openInbox(page: Page, search = '') {
  await stayLocal(page);
  await page.goto(`${PAGE}${search}`);
  // The first load pre-bundles the app's dependencies.
  await expect(page.locator('#dm-ana')).toBeVisible({ timeout: 180_000 });
}

const list = (page: Page) => page.getByRole('grid', { name: 'Notifications' });
const focusedRow = (page: Page) =>
  list(page).getAttribute('aria-activedescendant');
const doneIds = (page: Page) =>
  page.evaluate(() => window.__inboxDone.map((done) => done.id));
const shownRow = (page: Page) =>
  page.evaluate(() => window.__inboxShown.at(-1)?.row);

test.describe('desktop', () => {
  test.use({ viewport: { width: 1100, height: 900 } });

  test('e marks one row done per press, and Down goes on from the next row', async ({
    page,
  }) => {
    await openInbox(page);
    await list(page).focus();
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('ArrowDown');
    await expect.poll(() => focusedRow(page)).toBe('dm-ana');

    await page.keyboard.press('e');
    await expect.poll(() => doneIds(page)).toEqual(['dm-ana']);
    await expect.poll(() => focusedRow(page)).toBe('dm-leo');

    await page.keyboard.press('e');
    await expect.poll(() => doneIds(page)).toEqual(['dm-ana', 'dm-leo']);
    await expect.poll(() => focusedRow(page)).toBe('dm-mara');

    await page.keyboard.press('ArrowDown');
    await expect.poll(() => focusedRow(page)).toBe('dm-noor');
    await page.keyboard.press('ArrowUp');
    await expect.poll(() => focusedRow(page)).toBe('dm-mara');
  });

  test('after e on a previewed row, the next e and Down act on the row the preview moved to', async ({
    page,
  }) => {
    await openInbox(page);
    await page.locator('#dm-ana').click();
    await expect.poll(() => shownRow(page)).toBe('dm-ana');
    await list(page).focus();

    await page.keyboard.press('e');
    await expect.poll(() => shownRow(page)).toBe('dm-leo');
    await expect.poll(() => focusedRow(page)).toBe('dm-leo');

    await page.keyboard.press('e');
    await expect.poll(() => doneIds(page)).toEqual(['dm-ana', 'dm-leo']);
    await expect.poll(() => shownRow(page)).toBe('dm-mara');

    await page.keyboard.press('ArrowDown');
    await expect.poll(() => focusedRow(page)).toBe('dm-noor');
    await expect.poll(() => shownRow(page)).toBe('dm-noor');
  });

  test("a preview's own Mark done completes the shown row and moves on", async ({
    page,
  }) => {
    await openInbox(page);
    await page.locator('#dm-ana').click();
    await expect.poll(() => shownRow(page)).toBe('dm-ana');
    // On its way to the preview the pointer passes over another row.
    await page.locator('#dm-mara').hover();
    await expect.poll(() => focusedRow(page)).toBe('dm-mara');

    // As an email's checkmark in its top bar.
    await page.getByRole('button', { name: 'Mark dm-ana done' }).click();
    await expect.poll(() => doneIds(page)).toEqual(['dm-ana']);
    await expect.poll(() => shownRow(page)).toBe('dm-leo');
    await expect.poll(() => focusedRow(page)).toBe('dm-leo');

    await page.getByRole('button', { name: 'Mark dm-leo done' }).click();
    await expect.poll(() => doneIds(page)).toEqual(['dm-ana', 'dm-leo']);
    await expect.poll(() => shownRow(page)).toBe('dm-mara');
    await expect.poll(() => focusedRow(page)).toBe('dm-mara');
  });

  test('e right after Down completes the row Down reached, and the preview moves past it', async ({
    page,
  }) => {
    await openInbox(page);
    await page.locator('#dm-ana').click();
    await expect.poll(() => shownRow(page)).toBe('dm-ana');
    await list(page).focus();

    // Before the preview has followed Down to the next row.
    await page.keyboard.press('ArrowDown');
    await page.keyboard.press('e');

    await expect.poll(() => doneIds(page)).toEqual(['dm-leo']);
    await expect.poll(() => focusedRow(page)).toBe('dm-mara');
    await expect.poll(() => shownRow(page)).toBe('dm-mara');
  });

  test('e on the last row moves to the row above, past an unfolded stack', async ({
    page,
  }) => {
    await openInbox(page);
    await page
      .locator('#dm-stack')
      .getByRole('button', { name: /2 notifications/ })
      .click();
    await page.locator('#dm-ana').click();
    await expect.poll(() => shownRow(page)).toBe('dm-ana');
    await list(page).focus();

    const people = ['ana', 'leo', 'mara', 'noor', 'sam', 'theo', 'uma', 'vic'];
    for (const [index, name] of people.entries()) {
      await expect.poll(() => focusedRow(page)).toBe(`dm-${name}`);
      await page.keyboard.press('e');
      await expect
        .poll(() => doneIds(page))
        .toEqual(people.slice(0, index + 1).map((done) => `dm-${done}`));
    }

    await expect.poll(() => focusedRow(page)).toBe('dm-stack');
    await expect.poll(() => shownRow(page)).toBe('dm-stack');
  });

  test('e on the last of three unfolded notifications moves to the one before it', async ({
    page,
  }) => {
    await openInbox(page, '?three');
    await page
      .locator('#dm-stack')
      .getByRole('button', { name: /3 notifications/ })
      .click();
    await list(page).focus();
    await expect.poll(() => focusedRow(page)).toBe('dm-stack');
    for (let step = 0; step < 3; step++) {
      await page.keyboard.press('ArrowDown');
    }
    await expect.poll(() => focusedRow(page)).toBe('dm-stack/dm-stack-3');

    await page.keyboard.press('e');
    await expect.poll(() => doneIds(page)).toEqual(['dm-stack-3']);
    await expect.poll(() => focusedRow(page)).toBe('dm-stack/dm-stack-2');

    await page.keyboard.press('e');
    await expect
      .poll(() => doneIds(page))
      .toEqual(['dm-stack-3', 'dm-stack-2']);
    await expect.poll(() => focusedRow(page)).toBe('dm-stack');
  });

  test('e on an unfolded notification moves focus to what stays of its stack', async ({
    page,
  }) => {
    await openInbox(page);
    await page
      .locator('#dm-stack')
      .getByRole('button', { name: /2 notifications/ })
      .click();
    await list(page).focus();
    await expect.poll(() => focusedRow(page)).toBe('dm-stack');
    await page.keyboard.press('ArrowDown');
    await expect.poll(() => focusedRow(page)).toBe('dm-stack/dm-stack-1');

    await page.keyboard.press('e');
    await expect.poll(() => doneIds(page)).toEqual(['dm-stack-1']);
    await expect.poll(() => focusedRow(page)).toBe('dm-stack');

    await page.keyboard.press('e');
    await expect.poll(() => doneIds(page)).toEqual(['dm-stack-1', 'dm-stack']);
    await expect.poll(() => focusedRow(page)).toBe('dm-ana');
  });
});
