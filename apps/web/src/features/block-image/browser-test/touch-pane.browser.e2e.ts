import { expect, type Page, test } from '@playwright/test';

async function box(page: Page, testId: string) {
  const found = await page.getByTestId(testId).boundingBox();
  if (!found) throw new Error(`${testId} is not rendered`);
  return found;
}

test('a tall image fills the space between a floating header and bottom bar', async ({
  page,
}) => {
  await page.goto('/?pane');
  const header = await box(page, 'pane-header');
  const bar = await box(page, 'pane-bottom-bar');
  const top = header.y + header.height;
  const image = page.getByAltText('Tall scan');

  // Fit to the space's height, not the pane's: it starts below the header and
  // ends above the bar, and nothing pads it a second time.
  await expect
    .poll(async () => Math.round((await image.boundingBox())?.height ?? 0))
    .toBe(Math.round(bar.y - top));
  const fitted = await image.boundingBox();
  if (!fitted) throw new Error('The image is not rendered');
  // The zoom layer keeps a sub-pixel translate after fitting.
  expect(Math.abs(fitted.y - top)).toBeLessThanOrEqual(1);
  expect(Math.abs(fitted.y + fitted.height - bar.y)).toBeLessThanOrEqual(1);
});
