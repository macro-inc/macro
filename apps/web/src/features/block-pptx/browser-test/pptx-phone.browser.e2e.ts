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
  // No desktop ribbon or notes; the slides are the filmstrip, one row
  // under the slide.
  await expect(page.getByTestId('pptx-toolbar')).toHaveCount(0);
  await expect(page.getByTestId('pptx-notes')).toHaveCount(0);
  const strip = (await page.getByTestId('pptx-slide-rail').boundingBox())!;
  expect(strip.width).toBe(393);
  expect(strip.height).toBeLessThan(100);
  const stage = await page.getByTestId('pptx-stage').boundingBox();
  expect(stage?.width).toBeGreaterThan(300);
  for (const id of [
    'pptx-phone-top-bar',
    'pptx-present',
    'pptx-phone-toolbar',
    'pptx-phone-more',
  ])
    expect(await onScreen(page, id), id).toBe(true);
  // Tapping a slide in the filmstrip opens it; its place reads out in the
  // top bar.
  await page.getByTestId('pptx-thumbnail').nth(2).tap();
  await expect(page.getByTestId('pptx-status-slide')).toHaveText(/^3 \//);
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
  await expect(sheet.getByRole('radio', { name: 'Insert' })).toBeChecked();
  await expect(sheet.getByTestId('pptx-insert-textbox')).toBeVisible();
  await sheet.getByRole('radio', { name: 'Home' }).locator('..').tap();
  await expect(sheet.getByRole('toolbar', { name: 'Home' })).toBeVisible();
});

test('the top bar’s file sheet has Print, Export and Download', async ({
  page,
}) => {
  await open(page);
  await page.getByTestId('pptx-phone-file-open').tap();
  const sheet = page.getByTestId('pptx-phone-file');
  await expect(sheet).toBeVisible();
  await sheet.getByTestId('pptx-print-open').tap();
  await expect(page.getByTestId('pptx-print')).toBeVisible();
});

test('viewers get no edit toolbar on a phone', async ({ page }) => {
  await open(page, '&readonly');
  await expect(page.getByTestId('pptx-phone-toolbar')).toHaveCount(0);
  expect(await onScreen(page, 'pptx-present')).toBe(true);
});

test('a held finger on a filmstrip slide moves it', async ({
  page,
  context,
}) => {
  await open(page);
  const cdp = await context.newCDPSession(page);
  const ids = async () =>
    page.evaluate(async () =>
      (await window.pptxFixture.engine()!.outline()).slides.map((s) => s.id)
    );
  const before = await ids();
  const thumbs = page.getByTestId('pptx-thumbnail');
  const from = (await thumbs.nth(0).boundingBox())!;
  const to = (await thumbs.nth(2).boundingBox())!;
  const start = { x: from.x + from.width / 2, y: from.y + from.height / 2 };
  const end = { x: to.x + to.width * 0.8, y: to.y + to.height / 2 };
  await cdp.send('Input.dispatchTouchEvent', {
    type: 'touchStart',
    touchPoints: [start],
  });
  // Past the list's own long-press menu (700ms): the pick-up cancels it.
  await page.waitForTimeout(900);
  for (let i = 1; i <= 10; i++)
    await cdp.send('Input.dispatchTouchEvent', {
      type: 'touchMove',
      touchPoints: [
        {
          x: start.x + ((end.x - start.x) * i) / 10,
          y: start.y,
        },
      ],
    });
  await cdp.send('Input.dispatchTouchEvent', {
    type: 'touchEnd',
    touchPoints: [],
  });
  await expect
    .poll(ids)
    .toEqual([before[1], before[2], before[0], ...before.slice(3)]);
  // No menu opened for the held finger.
  await expect(page.getByRole('menu')).toHaveCount(0);
});

/** The title placeholder of slide 1, on screen. */
async function titlePoint(page: Page) {
  const deck = await page.evaluate(async () =>
    window.pptxFixture.engine()!.outline()
  );
  const t = deck.slides[0].shapes.find((s) => s.id === 2)!;
  const stage = (await page.getByTestId('pptx-stage').boundingBox())!;
  const k = stage.width / deck.width;
  return {
    x: stage.x + (t.x + t.w * 0.3) * k,
    y: stage.y + (t.y + t.h / 2) * k,
  };
}

test('closing the Format sheet with Escape gives the slide back its taps', async ({
  page,
}) => {
  await open(page);
  const at = await titlePoint(page);
  await page.touchscreen.tap(at.x, at.y);
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
  await page.getByTestId('pptx-phone-format').tap();
  await expect(page.getByTestId('pptx-format-pane')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('pptx-format-pane')).toHaveCount(0);
  // Focus is the slide's again, so one tap on the selected title edits it.
  await expect(page.getByTestId('pptx-stage')).toBeFocused();
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
  await page.touchscreen.tap(at.x, at.y);
  await expect(page.getByTestId('pptx-caret')).toBeAttached();
});

test('an Escape before focus reaches the Format sheet closes it and keeps the selection', async ({
  page,
}) => {
  await open(page);
  const at = await titlePoint(page);
  await page.touchscreen.tap(at.x, at.y);
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
  const format = page.getByTestId('pptx-phone-format');
  await format.tap();
  await expect(format).toHaveAttribute('aria-expanded', 'true');
  // The Escape lands on the toolbar button, before the sheet takes focus.
  await format.focus();
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('pptx-format-pane')).toHaveCount(0);
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
});
