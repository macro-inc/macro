import { expect, test } from '@playwright/test';

// The integrations outage notice sits in the space above the greeting on the
// new-conversation page (`?outage`), so dismissing it never moves the composer.
test('dismissing the outage notice leaves the composer where it is', async ({
  page,
}) => {
  // The first load compiles the fixture: slow on a busy machine.
  test.setTimeout(90_000);
  // Never reach a real service; the layout needs none.
  await page.route(/^https?:\/\/(?!127\.0\.0\.1)/, (route) =>
    route.fulfill({ status: 404, json: {} })
  );
  await page.goto('/?outage');
  const notice = page.getByText(/upstream issue/);
  const composer = page.getByRole('textbox', { name: 'Message the agent' });
  await expect(notice).toBeVisible({ timeout: 60_000 });
  await expect(composer).toBeVisible();

  const before = await composer.boundingBox();
  await page.screenshot({ path: test.info().outputPath('notice-shown.png') });
  await page.getByRole('button', { name: 'Dismiss' }).click();
  await expect(notice).toHaveCount(0);
  const after = await composer.boundingBox();
  await page.screenshot({
    path: test.info().outputPath('notice-dismissed.png'),
  });

  expect(before).not.toBeNull();
  expect(after?.y).toBeCloseTo(before?.y ?? Number.NaN, 0);
});
