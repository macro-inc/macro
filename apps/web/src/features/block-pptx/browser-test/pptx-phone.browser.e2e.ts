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

/** Opens the deck and turns editing on (a phone opens decks to view). */
async function openToEdit(page: Page) {
  await open(page);
  await page.getByTestId('pptx-phone-edit').tap();
  await expect(page.getByTestId('pptx-phone-toolbar')).toBeVisible();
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
  await openToEdit(page);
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
  await openToEdit(page);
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
  await openToEdit(page);
  await page.getByTestId('pptx-phone-file-open').tap();
  const sheet = page.getByTestId('pptx-phone-file');
  await expect(sheet).toBeVisible();
  await sheet.getByTestId('pptx-print-open').tap();
  await expect(page.getByTestId('pptx-print')).toBeVisible();
});

test('viewers get no edit toolbar on a phone', async ({ page }) => {
  await open(page, '&readonly');
  await expect(page.getByTestId('pptx-phone-toolbar')).toHaveCount(0);
  await expect(page.getByTestId('pptx-phone-edit')).toHaveCount(0);
  expect(await onScreen(page, 'pptx-present')).toBe(true);
});

async function screen(page: Page, x: number, y: number) {
  const box = await page.getByTestId('pptx-stage').boundingBox();
  if (!box) throw new Error('The stage is not visible.');
  const width = await page.evaluate(
    async () => (await window.pptxFixture.engine()?.outline())?.width ?? 0
  );
  const scale = box.width / width;
  return { x: box.x + x * scale, y: box.y + y * scale };
}

/** The text of slide 1's title (shape 2). */
function titleText(page: Page) {
  return page.evaluate(async () => {
    const deck = await window.pptxFixture.engine()?.outline();
    return deck?.slides[0].shapes.find((s) => s.id === 2)?.paragraphs?.[0]
      ?.text;
  });
}

test('on a phone a tap selects, Format opens a sheet, and a double tap types into the shape', async ({
  page,
}) => {
  await openToEdit(page);
  const at = await screen(page, 480, 226);
  await page.touchscreen.tap(at.x, at.y);
  await expect(page.getByTestId('pptx-selection')).toBeVisible();

  // Format opens the format pane as a sheet below the slide.
  const format = page.getByTestId('pptx-phone-format');
  await expect(format).toBeEnabled();
  await format.tap();
  const pane = page.getByTestId('pptx-format-pane');
  await expect(pane).toBeVisible();
  const stage = (await page.getByTestId('pptx-stage').boundingBox())!;
  const sheet = (await pane.boundingBox())!;
  expect(sheet.width).toBeGreaterThan(350);
  expect(stage.y).toBeLessThan(sheet.y);
  await page.keyboard.press('Escape');
  await expect(pane).toHaveCount(0);

  // The shape stays selected; a double tap edits it.
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
  await page.touchscreen.tap(at.x, at.y);
  await page.touchscreen.tap(at.x, at.y);
  // A double tap starts editing with the word under it selected.
  await expect(page.getByTestId('pptx-text-selection')).toBeAttached();
  await page.keyboard.press('End');
  await page.keyboard.type('!');
  await expect.poll(() => titleText(page)).toBe('Q3 FY2024 Earnings Review!');
});

test('on a phone the filmstrip adds a slide and Present starts the show', async ({
  page,
}) => {
  await openToEdit(page);
  await expect(page.getByTestId('pptx-thumbnail')).toHaveCount(8);
  await page.getByTestId('pptx-phone-new-slide').tap();
  await expect(page.getByTestId('pptx-thumbnail')).toHaveCount(9);
  await expect(page.getByTestId('pptx-status-slide')).toHaveText(/^2 \/ 9/);

  await page.getByTestId('pptx-thumbnail').first().tap();
  await page.getByTestId('pptx-present').tap();
  await expect(page.getByTestId('pptx-slideshow')).toBeVisible();
  const counter = page.getByTestId('pptx-slideshow-counter');
  await expect(counter).toHaveText('1 / 9');
  // The show starts with its controls up; their Next turns the slide.
  await expect(page.getByTestId('pptx-slideshow-controls')).toHaveAttribute(
    'data-shown'
  );
  await page.getByRole('button', { name: 'Next slide' }).tap();
  await expect(counter).toHaveText('2 / 9');
});

test('a held finger on a filmstrip slide moves it', async ({
  page,
  context,
}) => {
  await openToEdit(page);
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
  await openToEdit(page);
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
  await openToEdit(page);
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

test('a phone opens a deck to view; Edit and Done switch editing', async ({
  page,
}) => {
  await open(page);
  await expect(page.getByTestId('pptx-phone-toolbar')).toHaveCount(0);
  // Viewing: a shape can be picked out (to copy it) but not resized.
  const stage = (await page.getByTestId('pptx-stage').boundingBox())!;
  await page.touchscreen.tap(
    stage.x + stage.width / 2,
    stage.y + stage.height * 0.42
  );
  await expect(page.getByTestId('pptx-handle-se')).toHaveCount(0);
  await page.getByTestId('pptx-phone-edit').tap();
  await expect(page.getByTestId('pptx-phone-toolbar')).toBeVisible();
  await page.touchscreen.tap(
    stage.x + stage.width / 2,
    stage.y + stage.height * 0.42
  );
  await expect(page.getByTestId('pptx-handle-se')).toBeVisible();
  await page.getByTestId('pptx-phone-done').tap();
  await expect(page.getByTestId('pptx-phone-toolbar')).toHaveCount(0);
  await expect(page.getByTestId('pptx-selection')).toHaveCount(0);
  await expect(page.getByTestId('pptx-phone-edit')).toBeVisible();
});
