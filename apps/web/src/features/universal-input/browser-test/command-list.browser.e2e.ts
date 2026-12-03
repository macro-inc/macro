import { expect, type Page, test } from '@playwright/test';

async function openCommandK(page: Page) {
  await page
    .getByRole('button', { name: 'Open Command K', exact: true })
    .click();
  const dialog = page.getByRole('dialog');
  const input = dialog.getByPlaceholder('Search...', { exact: true });
  await expect(input).toBeFocused();
  return { dialog, input };
}

test('keeps Search for selected unless the first row holds the typed words', async ({
  page,
}) => {
  await page.goto('/?command-menu&eligible&no-universal&cache-search');
  const { dialog, input } = await openCommandK(page);
  const selected = dialog.locator('[role="option"][aria-selected="true"]');
  const longChat = dialog.getByRole('option', { name: /Help me plan/ });

  await input.fill('hdsmt');
  await expect(longChat).toBeVisible();
  await expect(selected).toHaveText(/Search for “hdsmt”/);

  await input.fill('meeting notes');
  await expect(selected).toContainText('Help me plan');
});

test('finds a channel written as #name', async ({ page }) => {
  await page.goto('/?command-menu&eligible&no-universal&cache-search');
  const { dialog, input } = await openCommandK(page);
  const selected = dialog.locator('[role="option"][aria-selected="true"]');

  await input.fill('#sal');
  await expect(selected).toContainText('sales');
  await expect(
    dialog.getByRole('option', { name: /Help me plan/ })
  ).toHaveCount(0);
});

test('reopens on All after another category was chosen', async ({ page }) => {
  await page.goto('/?command-menu&eligible&no-universal');
  const { dialog, input } = await openCommandK(page);
  const category = dialog.getByRole('radio', { checked: true });
  await expect(category).toHaveAccessibleName('All');

  await page.keyboard.press('Tab');
  await expect(category).toHaveAccessibleName(/^Command/);
  await page.keyboard.press('Escape');
  await expect(input).not.toBeVisible();

  await openCommandK(page);
  await expect(category).toHaveAccessibleName('All');
  await input.fill('sales');
  await expect(dialog.getByRole('option', { name: 'sales' })).toBeVisible();
});

test('typing after a category is clicked goes on in the field', async ({
  page,
}) => {
  await page.goto('/?command-menu&eligible&no-universal&cache-search');
  const { dialog, input } = await openCommandK(page);
  const checked = dialog.getByRole('radio', { checked: true });
  // The category already picked: the click changes nothing but still lands.
  await dialog.getByText('All', { exact: true }).click();
  await expect(checked).toHaveAccessibleName('All');
  await expect(input).toBeFocused();
  await page.keyboard.type('sal');
  await dialog.getByText('Channels', { exact: true }).click();
  await expect(checked).toHaveAccessibleName(/^Channels/);
  await expect(input).toBeFocused();
  await page.keyboard.type('es');
  await expect(input).toHaveValue('sales');
  await expect(dialog.getByRole('option', { name: 'sales' })).toBeVisible();
});

test('arrow keys on a focused category move between categories and keep focus there', async ({
  page,
}) => {
  await page.goto('/?command-menu&eligible&no-universal');
  const { dialog } = await openCommandK(page);
  const checked = dialog.getByRole('radio', { checked: true });
  await dialog.getByRole('radio', { name: /^Channels/ }).focus();
  await page.keyboard.press('ArrowLeft');
  await expect(checked).toHaveAccessibleName(/^Projects/);
  await expect(dialog.getByRole('radio', { name: /^Projects/ })).toBeFocused();
});

test('never adds a line to the field, with or without rows', async ({
  page,
}) => {
  await page.goto('/?command-menu&eligible&no-universal');
  const { dialog, input } = await openCommandK(page);
  await page.keyboard.press('Tab');
  await input.fill('zzqx');
  await expect(dialog.getByRole('option')).toHaveCount(0);
  await input.press('Shift+Enter');
  await input.press('Enter');
  await expect(input).toHaveValue('zzqx');
});
