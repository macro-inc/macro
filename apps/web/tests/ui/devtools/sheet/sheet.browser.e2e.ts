import { expect, type Page, test } from '@playwright/test';

const PHONE = { width: 390, height: 844 };

test.use({ viewport: PHONE, hasTouch: true, isMobile: true });

async function open(page: Page) {
  await page.goto('/tests/ui/devtools/index.html');
  const sheet = page.getByTestId('devtools-sheet');
  await expect(sheet).toBeVisible();
  // The sheet slides in: wait until it rests before measuring or dragging.
  await expect(sheet).not.toHaveAttribute('data-transitioning');
  return sheet;
}

/** Puts one finger down at (x, fromY), drags it to toY, and lifts it. */
async function swipe(page: Page, x: number, fromY: number, toY: number) {
  const touch = await page.context().newCDPSession(page);
  const steps = 8;

  await touch.send('Input.dispatchTouchEvent', {
    type: 'touchStart',
    touchPoints: [{ x, y: fromY }],
  });
  for (let step = 1; step <= steps; step++) {
    const y = fromY + ((toY - fromY) * step) / steps;
    await touch.send('Input.dispatchTouchEvent', {
      type: 'touchMove',
      touchPoints: [{ x, y }],
    });
  }
  await touch.send('Input.dispatchTouchEvent', {
    type: 'touchEnd',
    touchPoints: [],
  });
}

test('opens full screen in place of the floating window', async ({ page }) => {
  const sheet = await open(page);

  const box = await sheet.boundingBox();
  if (!box) throw new Error('The devtools sheet is not on the page.');
  // A sheet keeps an 8px gutter on each side of the screen.
  expect(box.x).toBeLessThanOrEqual(8);
  expect(box.y).toBeLessThanOrEqual(8);
  expect(box.x + box.width).toBeGreaterThanOrEqual(PHONE.width - 8);
  expect(box.y + box.height).toBeGreaterThanOrEqual(PHONE.height - 8);

  await expect(page.getByTestId('floating-window')).toHaveCount(0);
});

test('shows only the phone tabs that are available, in order', async ({
  page,
}) => {
  const sheet = await open(page);

  const pills = await sheet.locator('button[aria-pressed]').allTextContents();
  expect(pills).toContain('Phone early');
  expect(pills.indexOf('Phone late')).toBeGreaterThan(
    pills.indexOf('Phone early')
  );
  // A desktop tab, an unavailable tab, and a source with no tab of its own.
  expect(pills).not.toContain('Desktop only');
  expect(pills).not.toContain('Phone unavailable');
  expect(pills).not.toContain('Sheet fixture');
});

test('switches tabs', async ({ page }) => {
  const sheet = await open(page);

  await sheet.getByRole('button', { name: 'Phone early' }).tap();
  await expect(sheet.getByText('Phone early: First row')).toBeVisible();

  await sheet.getByRole('button', { name: 'Phone late' }).tap();
  await expect(sheet.getByText('Phone late: Second row')).toBeVisible();
  await expect(sheet.getByText('Phone early: First row')).toBeHidden();
});

test('keeps rows and the close button at least 44px tall', async ({ page }) => {
  const sheet = await open(page);
  await sheet.getByRole('button', { name: 'Phone early' }).tap();

  // The row is the element around its text.
  const row = await sheet
    .getByText('Phone early: First row')
    .locator('xpath=..')
    .boundingBox();
  const close = await sheet
    .getByRole('button', { name: 'Close devtools' })
    .boundingBox();
  if (!row || !close) throw new Error('The row or the button is missing.');

  expect(row.height).toBeGreaterThanOrEqual(44);
  expect(close.height).toBeGreaterThanOrEqual(44);
  expect(close.width).toBeGreaterThanOrEqual(44);
});

test('closes from its button', async ({ page }) => {
  const sheet = await open(page);

  await sheet.getByRole('button', { name: 'Close devtools' }).tap();

  await expect(sheet).toBeHidden();
});

test('closes on a swipe down from its handle', async ({ page }) => {
  const sheet = await open(page);

  await swipe(page, PHONE.width / 2, 20, 600);

  await expect(sheet).toBeHidden();
});
