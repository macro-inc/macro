import { expect, type Page, test } from '@playwright/test';

const fixture = '/tests/functional/database-entity-cell-tab/index.html';

async function openOwnerPicker(page: Page, search: string) {
  await page.routeWebSocket('**', (socket) => socket.close());
  await page.route('https://**', (route) => route.abort());
  await page.route('**/__macro_dev/**', (route) => route.abort());
  await page.goto(fixture);
  await page.getByRole('button', { name: 'Owner: Ada Lovelace' }).focus();
  await page.keyboard.type(search);
  await expect(page.getByRole('list', { name: 'People' })).toBeVisible();
}

test('Tab saves the person a search chose and edits the next cell', async ({
  page,
}) => {
  await openOwnerPicker(page, 'gr');
  await page.keyboard.press('Tab');
  await expect(page.getByRole('textbox', { name: 'Edit Notes' })).toBeFocused();
  await expect(page.getByRole('list', { name: 'People' })).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Owner: Grace Hopper' })
  ).toBeVisible();
});

test('Shift+Tab without a search keeps the person and edits the previous cell', async ({
  page,
}) => {
  await openOwnerPicker(page, '@');
  await page.keyboard.press('Shift+Tab');
  await expect(page.getByRole('textbox', { name: 'Edit Title' })).toBeFocused();
  await expect(page.getByRole('list', { name: 'People' })).toHaveCount(0);
  await expect(
    page.getByRole('button', { name: 'Owner: Ada Lovelace' })
  ).toBeVisible();
});
