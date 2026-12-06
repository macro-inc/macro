import { expect, test } from '@playwright/test';
import { stayLocal } from './stay-local';

const PAGE =
  '/src/features/notifications-inbox/browser-test/notifications-view.html';

test.describe('desktop notification filters', () => {
  test.use({ viewport: { width: 1100, height: 900 } });

  test('excludes, isolates, restores, and persists None', async ({ page }) => {
    await stayLocal(page);
    await page.goto(PAGE, { waitUntil: 'commit' });
    await expect(page.locator('#dm-ana')).toBeVisible({ timeout: 180_000 });
    await page.getByRole('button', { name: 'Filter notifications' }).click();
    const messages = page.getByRole('menuitemcheckbox', {
      name: 'Messages',
      exact: true,
    });
    await expect(messages).toBeChecked();
    await messages.click();
    await expect(messages).not.toBeChecked();
    await expect(page.locator('#dm-ana')).toBeHidden();
    await messages.hover();
    await page
      .getByRole('button', { name: 'Select only Messages', exact: true })
      .click();
    await expect(messages).toBeChecked();
    await expect(page.locator('#dm-ana')).toBeVisible();
    await expect(
      page.getByRole('menuitemcheckbox', { name: 'Email', exact: true })
    ).not.toBeChecked();
    await messages.focus();
    await page.keyboard.press('Shift+Enter');
    await expect(
      page.getByRole('menuitemcheckbox', { name: 'Email', exact: true })
    ).toBeChecked();
    // Bulk actions belong to the menu's roving keyboard focus too.
    await page.keyboard.press('Home');
    await expect(
      page.getByRole('menuitem', { name: 'Select all', exact: true })
    ).toBeFocused();
    await page.keyboard.press('ArrowDown');
    await expect(
      page.getByRole('menuitem', { name: 'None', exact: true })
    ).toBeFocused();
    await page.keyboard.press('Enter');
    await page.keyboard.press('Escape');
    await expect(page.locator('#dm-ana')).toBeHidden();
    await expect(
      page.getByRole('button', { name: 'Clear notifications' })
    ).toBeDisabled();
    await page.reload({ waitUntil: 'commit' });
    await expect(
      page.getByRole('button', { name: 'Clear notifications' })
    ).toBeDisabled({ timeout: 180_000 });
    await page.getByRole('button', { name: 'Filter notifications' }).click();
    await page.getByRole('menuitem', { name: 'Reset filters' }).click();
    await expect(messages).toBeChecked();
    await page.keyboard.press('Escape');
    await expect(page.locator('#dm-ana')).toBeVisible();
  });
});

for (const viewport of [
  { width: 390, height: 844 },
  { width: 1024, height: 768 },
]) {
  test.describe(`touch notification filters ${viewport.width}`, () => {
    test.use({ viewport, hasTouch: true, isMobile: true });
    test('keeps Only and All tappable and applies changes before closing', async ({
      page,
    }) => {
      await stayLocal(page);
      await page.goto(PAGE, { waitUntil: 'commit' });
      await expect(page.locator('#dm-ana')).toBeVisible({ timeout: 180_000 });
      if (viewport.width === 1024) {
        await page
          .getByRole('button', { name: 'Filter notifications' })
          .focus();
        await page.keyboard.press('Enter');
      } else
        await page.getByRole('button', { name: 'Filter notifications' }).tap();
      const sheet = page.getByRole('dialog', { name: 'Notification filters' });
      await expect(sheet).toBeVisible();
      await sheet
        .getByRole('button', { name: 'Select only Messages', exact: true })
        .tap();
      await expect(
        sheet.getByRole('checkbox', { name: 'Messages', exact: true })
      ).toBeChecked();
      await expect(
        sheet.getByRole('checkbox', { name: 'Email', exact: true })
      ).not.toBeChecked();
      await sheet
        .getByRole('button', { name: 'Select all', exact: true })
        .last()
        .tap();
      await expect(
        sheet.getByRole('checkbox', { name: 'Email', exact: true })
      ).toBeChecked();
      await sheet.getByRole('button', { name: 'None', exact: true }).tap();
      await sheet
        .getByRole('button', { name: 'Show notifications', exact: true })
        .tap();
      await expect(sheet).toBeHidden();
      await expect(page.locator('#dm-ana')).toBeHidden();
      await page.getByRole('button', { name: 'Filter notifications' }).tap();
      await sheet
        .getByRole('button', { name: 'Reset filters', exact: true })
        .tap();
      await sheet
        .getByRole('button', { name: 'Show notifications', exact: true })
        .tap();
      await expect(page.locator('#dm-ana')).toBeVisible();
    });
  });
}
