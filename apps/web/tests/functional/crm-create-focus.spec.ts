import { expect, type Page, test } from '@playwright/test';

const fixture = '/tests/functional/crm-create-focus/index.html';

async function openFixture(page: Page) {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto(fixture);
}

const createMenu = (page: Page) =>
  page.getByRole('button', { name: 'Create CRM record' });

for (const item of ['Company', 'Contact'] as const) {
  test(`keyboard: Escape on a new ${item.toLowerCase()} opened from the create menu gives focus back to the menu`, async ({
    page,
  }) => {
    await openFixture(page);
    await createMenu(page).focus();
    await page.keyboard.press('Enter');
    const choice = page.getByRole('menuitem', { name: new RegExp(`^${item}`) });
    await expect(page.getByRole('menuitem').first()).toBeFocused();
    if (item === 'Contact') await page.keyboard.press('ArrowDown');
    await expect(choice).toBeFocused();
    await page.keyboard.press('Enter');
    const dialog = page.getByRole('dialog');
    await expect(dialog).toBeVisible();

    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden();
    await expect(createMenu(page)).toBeFocused();
  });

  test(`mouse: closing a new ${item.toLowerCase()} gives focus back to the create menu`, async ({
    page,
  }) => {
    await openFixture(page);
    await createMenu(page).click();
    await page.getByRole('menuitem', { name: new RegExp(`^${item}`) }).click();
    const dialog = page.getByRole('dialog');
    await expect(dialog).toBeVisible();

    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden();
    await expect(createMenu(page)).toBeFocused();
  });

  test(`mouse: one Escape closes a new ${item.toLowerCase()} while the pointer rests on its close button`, async ({
    page,
  }) => {
    await page.clock.install();
    await openFixture(page);
    await createMenu(page).click();
    await page.getByRole('menuitem', { name: new RegExp(`^${item}`) }).click();
    const dialog = page.getByRole('dialog');
    await dialog.getByRole('button', { name: 'Close' }).hover();
    // Past the 400 ms a hover takes to show a tooltip, as when the dialog
    // opens under the pointer that pressed its opener.
    await page.clock.runFor(1000);

    await page.keyboard.press('Escape');
    await expect(dialog).toBeHidden();
    await expect(createMenu(page)).toBeFocused();
  });
}
