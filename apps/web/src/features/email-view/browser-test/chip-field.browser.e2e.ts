import { expect, test } from '@playwright/test';

// When this fails, a keyboard user who tabs onto a filter chip's remove button
// sees nothing mark it, so cannot tell which chip Enter would remove.
test("a chip's remove button shows a ring when the keyboard reaches it", async ({
  page,
}) => {
  await page.goto('/src/features/email-view/browser-test/chip-field.html');
  const field = page.getByRole('combobox', { name: 'People' });
  const remove = page.getByRole('button', { name: 'Remove bob@example.com' });
  // The first load pre-bundles the app's dependencies.
  await expect(field).toBeVisible({ timeout: 180_000 });
  await expect(remove).toHaveCSS('box-shadow', 'none');

  await field.focus();
  await page.keyboard.press('Shift+Tab');
  await expect(remove).toBeFocused();
  await expect(remove).toHaveCSS('box-shadow', /0px 0px 0px 2px/);
  await page.locator('main').screenshot({
    path: test.info().outputPath('chip-remove-focus.png'),
  });
});

test('refreshing a selected person keeps the typed People query', async ({
  page,
}) => {
  await page.goto(
    '/src/features/email-view/browser-test/chip-field.html?people'
  );
  const input = page.getByRole('combobox');
  await expect(input).toBeVisible({ timeout: 180_000 });
  await input.fill('ann');
  await page.evaluate(() =>
    window.dispatchEvent(new Event('refresh-directory'))
  );
  const person = page.getByRole('option', {
    name: 'Ann (ann@example.com)',
    selected: true,
  });
  await expect(person).toBeVisible();
  await expect(input).toHaveValue('ann');
  await person.click();
  await expect(person).toHaveCount(0);
  await expect(input).toHaveValue('');
  await input.fill('bob@example.com');
  await expect(
    page.getByRole('option', { name: 'Add bob@example.com' })
  ).toBeVisible();
});
