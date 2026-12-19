import { expect, test } from '@playwright/test';

const fixture = '/tests/functional/channel-loading-chrome/index.html';

test.use({
  viewport: { width: 390, height: 844 },
  isMobile: true,
  hasTouch: true,
});

test('a loading channel keeps the page New button off its skeleton', async ({
  page,
}) => {
  await page.goto(fixture);
  await expect(
    page.getByRole('status', { name: 'Loading conversation' })
  ).toBeVisible();
  await expect(page.getByRole('button', { name: 'New' })).toHaveCount(0);

  await page.evaluate(() => window.finishLoading());
  await expect(page.getByRole('button', { name: 'New' })).toBeVisible();
});

test('a loading call panel leaves the floating chrome alone', async ({
  page,
}) => {
  await page.goto(`${fixture}?inPlace`);
  await expect(
    page.getByRole('status', { name: 'Loading conversation' })
  ).toBeVisible();
  await expect(page.getByRole('button', { name: 'New' })).toBeVisible();
});
