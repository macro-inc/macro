import { expect, test } from '@playwright/test';

test('a prompt Cursor wrote when a subagent finished reads as a task row, not the viewer prompt', async ({
  page,
}) => {
  await page.goto('/cursor-task.html');
  // The dev server transforms the app's modules on first load.
  await expect(
    page.getByText('The audit found nothing to change.')
  ).toBeVisible({ timeout: 30_000 });
  const bubbles = page.locator('[data-user-message-bubble]');
  await expect(bubbles).toHaveCount(1);
  await expect(bubbles).toHaveText('Audit the change in the background');
  await expect(
    page.getByText('Subagent "Audit the change" finished', { exact: true })
  ).toBeVisible();
  await expect(page.locator('main')).not.toContainText(
    /system_notification|user_query|follow-up actions/
  );
  await page
    .locator('main')
    .screenshot({ path: test.info().outputPath('cursor-task.png') });
});
