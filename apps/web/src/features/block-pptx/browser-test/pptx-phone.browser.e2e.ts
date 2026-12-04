import { expect, type Page, test } from '@playwright/test';

const KITCHEN_SINK = 'generated/kitchen-sink-financial.pptx';

test.use({
  viewport: { width: 393, height: 852 },
  isMobile: true,
  hasTouch: true,
});

async function open(page: Page, query = '') {
  await page.goto(
    `/?phone&autosave=0&deck=${encodeURIComponent(KITCHEN_SINK)}${query}`
  );
  await expect(page.getByTestId('pptx-editor')).toBeVisible();
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
}

/** Whether an element lies inside the viewport. */
async function onScreen(page: Page, testId: string) {
  const box = await page.getByTestId(testId).boundingBox();
  const size = page.viewportSize();
  return (
    !!box &&
    !!size &&
    box.x >= 0 &&
    box.y >= 0 &&
    box.x + box.width <= size.width &&
    box.y + box.height <= size.height
  );
}

test('a phone shows the slide full width with a filmstrip and a bottom toolbar', async ({
  page,
}) => {
  await open(page);
  // No desktop ribbon, rail, notes or status bar.
  await expect(page.getByTestId('pptx-toolbar')).toHaveCount(0);
  await expect(page.getByTestId('pptx-slide-rail')).toHaveCount(1);
  const stage = await page.getByTestId('pptx-stage').boundingBox();
  expect(stage?.width).toBeGreaterThan(300);
  for (const id of [
    'pptx-phone-top-bar',
    'pptx-present',
    'pptx-phone-toolbar',
    'pptx-phone-more',
  ])
    expect(await onScreen(page, id), id).toBe(true);
  // The filmstrip is one row under the slide; tapping a slide opens it.
  await page.getByTestId('pptx-thumbnail').nth(2).tap();
  await expect(page.getByTestId('pptx-status-slide')).toHaveText(/^3 \//);
  // The slide's place reads out in the top bar.
  await expect(page.getByTestId('pptx-thumbnail').nth(2)).toHaveAttribute(
    'aria-current',
    'true'
  );
});

test('the bottom toolbar opens the ribbon commands in a sheet', async ({
  page,
}) => {
  await open(page);
  await expect(page.getByTestId('pptx-phone-format')).toBeDisabled();
  await page.getByTestId('pptx-phone-insert').tap();
  const sheet = page.getByTestId('pptx-phone-ribbon');
  await expect(sheet).toBeVisible();
  await expect(sheet.getByTestId('pptx-phone-tab-insert')).toHaveAttribute(
    'aria-selected',
    'true'
  );
  await expect(sheet.getByTestId('pptx-insert-textbox')).toBeVisible();
  await sheet.getByTestId('pptx-phone-tab-home').tap();
  await expect(sheet.getByRole('toolbar', { name: 'Home' })).toBeVisible();
});

test('viewers get no edit toolbar on a phone', async ({ page }) => {
  await open(page, '&readonly');
  await expect(page.getByTestId('pptx-phone-toolbar')).toHaveCount(0);
  expect(await onScreen(page, 'pptx-present')).toBe(true);
});
