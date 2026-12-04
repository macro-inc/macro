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
