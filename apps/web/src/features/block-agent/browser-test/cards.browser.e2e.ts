import { expect, test } from '@playwright/test';

test.setTimeout(60_000);

test('a presented card starts at the left edge of the reply text', async ({
  page,
}) => {
  await page.goto('/cards.html');
  const cards = page.getByRole('region', { name: 'Created' });
  const text = page.getByText('I created the short version of the doc.');
  await expect(cards).toBeVisible({ timeout: 30_000 });
  await expect(text).toBeVisible();

  const card = (await cards.boundingBox())!;
  const reply = (await text.boundingBox())!;
  expect(Math.abs(card.x - reply.x)).toBeLessThanOrEqual(1);
  await page.screenshot({ path: test.info().outputPath('card.png') });
});
