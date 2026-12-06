import { type CDPSession, expect, type Page, test } from '@playwright/test';

const KITCHEN_SINK = 'generated/kitchen-sink-financial.pptx';

test.use({
  viewport: { width: 393, height: 852 },
  isMobile: true,
  hasTouch: true,
});

async function present(page: Page) {
  await page.goto(`/?deck=${encodeURIComponent(KITCHEN_SINK)}&autosave=0`);
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
  // The fixture's ribbon may not fit a phone; F5 presents from the start.
  await page.getByTestId('pptx-stage').focus();
  await page.keyboard.press('F5');
  await expect(page.getByTestId('pptx-slideshow')).toBeVisible();
  await expect(page.getByTestId('pptx-slideshow-counter')).toHaveText(/^1 \//);
}

async function swipe(cdp: CDPSession, from: number, to: number, y: number) {
  await cdp.send('Input.dispatchTouchEvent', {
    type: 'touchStart',
    touchPoints: [{ x: from, y }],
  });
  for (let i = 1; i <= 8; i++)
    await cdp.send('Input.dispatchTouchEvent', {
      type: 'touchMove',
      touchPoints: [{ x: from + ((to - from) * i) / 8, y }],
    });
  await cdp.send('Input.dispatchTouchEvent', {
    type: 'touchEnd',
    touchPoints: [],
  });
}

test('a show advances and goes back by taps and swipes on a phone', async ({
  page,
  context,
}) => {
  const cdp = await context.newCDPSession(page);
  await present(page);
  const counter = page.getByTestId('pptx-slideshow-counter');
  // A tap on the right of the screen advances, on the left goes back.
  await page.touchscreen.tap(330, 420);
  await expect(counter).toHaveText(/^2 \//);
  await page.touchscreen.tap(40, 420);
  await expect(counter).toHaveText(/^1 \//);
  // A swipe left advances, right goes back, without also tapping.
  await swipe(cdp, 340, 60, 420);
  await expect(counter).toHaveText(/^2 \//);
  await swipe(cdp, 60, 340, 420);
  await expect(counter).toHaveText(/^1 \//);
});

test('turning the phone refits the slide', async ({ page }) => {
  await present(page);
  await page.setViewportSize({ width: 852, height: 393 });
  const canvas = page.getByTestId('pptx-slideshow-canvas');
  await expect
    .poll(async () => (await canvas.boundingBox())?.height ?? 0)
    .toBeGreaterThan(330);
  const box = (await canvas.boundingBox())!;
  expect(box.x).toBeGreaterThanOrEqual(0);
  expect(box.x + box.width).toBeLessThanOrEqual(852 + 1);
  expect(box.y + box.height).toBeLessThanOrEqual(393 + 1);
});
