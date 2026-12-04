import { expect, test } from '@playwright/test';

test('on a phone the find bar opens below the floating top bar, inside the screen, and its close button takes a tap', async ({
  page,
}) => {
  await page.goto('/');
  await expect(page.locator('html')).toHaveAttribute(
    'data-touch-device',
    'true'
  );
  await page.locator('[data-page-number="1"]').tap();
  // An iPhone's keyboard finds with Cmd+F, whatever the machine running the test.
  await page.keyboard.press('Meta+f');
  await expect(page.getByPlaceholder('Find')).toBeFocused();

  const bar = await page.locator('[data-find-bar]').boundingBox();
  const topBar = await page.getByTestId('touch-top-bar').boundingBox();
  const width = page.viewportSize()?.width ?? 0;
  expect(bar).not.toBeNull();
  expect(topBar).not.toBeNull();
  if (!bar || !topBar) return;
  expect(bar.y).toBeGreaterThanOrEqual(topBar.y + topBar.height);
  expect(bar.x).toBeGreaterThanOrEqual(0);
  expect(bar.x + bar.width).toBeLessThanOrEqual(width);

  await page
    .getByRole('button', { name: 'Close find bar' })
    .tap({ timeout: 5_000 });
  await expect(page.getByPlaceholder('Find')).toHaveCount(0);
});
