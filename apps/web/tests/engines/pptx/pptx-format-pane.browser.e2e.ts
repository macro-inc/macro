import { expect, type Locator, type Page, test } from '@playwright/test';

const KITCHEN_SINK = 'generated/kitchen-sink-financial.pptx';

async function open(page: Page) {
  await page.goto(`/?deck=${encodeURIComponent(KITCHEN_SINK)}&autosave=0`);
  await expect(page.getByTestId('pptx-editor')).toBeVisible();
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
}

function outline(page: Page) {
  return page.evaluate(async () => {
    const engine = window.pptxFixture.engine();
    if (!engine) throw new Error('No presentation is open.');
    return engine.outline();
  });
}

/** Screen position of a slide point. */
async function screen(page: Page, x: number, y: number) {
  const box = await page.getByTestId('pptx-stage').boundingBox();
  if (!box) throw new Error('The stage is not visible.');
  const deck = await outline(page);
  const scale = box.width / deck.width;
  return { x: box.x + x * scale, y: box.y + y * scale };
}

const pane = (page: Page) => page.getByTestId('pptx-format-pane');

/** Picks one option of a segmented control in the pane. */
async function choose(page: Page, name: string) {
  await pane(page)
    .getByRole('radio', { name, exact: true })
    .locator('..')
    .click();
}

async function boxes(locators: Locator[]) {
  return Promise.all(
    locators.map(async (l) => {
      const b = await l.boundingBox();
      if (!b) throw new Error('A control is not visible.');
      return b;
    })
  );
}

/** The title of slide 1 (id 256, shape 2). */
async function formatTitle(page: Page) {
  const at = await screen(page, 480, 226);
  await page.mouse.click(at.x, at.y);
  await page.mouse.click(at.x, at.y, { button: 'right' });
  await page.getByRole('menuitem', { name: /Format (shape|text)/ }).click();
  await expect(pane(page)).toBeVisible();
}

const title = async (page: Page) =>
  (await outline(page)).slides[0].shapes.find((s) => s.id === 2);

test('the Format pane shows effective line values on one control column', async ({
  page,
}) => {
  await open(page);
  await formatTitle(page);
  // Placeholders inherit no outline: No line is selected, nothing blank.
  const inherited = (await title(page))?.line;
  expect(inherited?.none).toBe(true);
  await expect(
    pane(page).getByRole('radio', { name: 'No line', exact: true })
  ).toBeChecked();

  await choose(page, 'Solid line');
  await expect.poll(async () => (await title(page))?.line?.none).toBe(false);
  const width = page.getByTestId('pptx-pane-line-width');
  await expect(width).not.toHaveValue('');
  await expect(page.getByTestId('pptx-pane-line-color')).toContainText('#');
  await expect(page.getByTestId('pptx-pane-line-dash')).toContainText('Solid');
  await expect(page.getByTestId('pptx-pane-line-tail')).toContainText('None');

  await width.fill('3');
  await width.press('Enter');
  await expect.poll(async () => (await title(page))?.line?.width).toBe(3);

  await page.getByTestId('pptx-pane-line-dash').click();
  await page.getByRole('option', { name: 'Round dot' }).click();
  await expect.poll(async () => (await title(page))?.line?.dash).toBe('sysDot');

  // Every control in the Line section starts and ends on the same column.
  const controls = await boxes([
    page.getByTestId('pptx-pane-line-color'),
    // The number box's frame, around its input.
    width.locator('..'),
    page.getByTestId('pptx-pane-line-dash'),
    page.getByTestId('pptx-pane-line-head'),
    page.getByTestId('pptx-pane-line-tail'),
  ]);
  const rights = controls.map((b) => Math.round(b.x + b.width));
  const lefts = controls.map((b) => Math.round(b.x));
  expect(new Set(rights).size).toBe(1);
  expect(new Set(lefts).size).toBe(1);

  await choose(page, 'No line');
  await expect.poll(async () => (await title(page))?.line?.none).toBe(true);
  await expect(page.getByTestId('pptx-pane-line-color')).toHaveCount(0);
});

test('the Text box tab shows the title’s inherited text box and paragraph values', async ({
  page,
}) => {
  await open(page);
  await formatTitle(page);
  await pane(page)
    .getByRole('radio', { name: 'Text box', exact: true })
    .locator('..')
    .click();
  const body = (await title(page))?.body;
  expect(body).toBeDefined();
  await expect(page.getByTestId('pptx-pane-anchor')).not.toContainText('—');
  await expect(page.getByTestId('pptx-pane-autofit')).not.toContainText('—');
  const format = (await title(page))?.paragraphs?.[0].format;
  expect(format?.lineSpacing).toBeDefined();
  await expect(page.getByTestId('pptx-pane-line-spacing')).toHaveValue(
    String(format?.lineSpacing)
  );
});

test('a fill edit keeps the fill settings it does not change', async ({
  page,
}) => {
  await open(page);
  await formatTitle(page);
  await choose(page, 'Solid');
  await expect.poll(async () => (await title(page))?.fillKind).toBe('solid');

  const transparency = page.getByTestId('pptx-pane-fill-transparency');
  await transparency.fill('40');
  await transparency.press('Enter');
  await expect
    .poll(async () => (await title(page))?.fillAlpha)
    .toBeCloseTo(0.6, 2);
  // The pane reads the transparency back from the shape.
  await expect(transparency).toHaveValue(/^40/);

  await choose(page, 'Gradient');
  await expect
    .poll(async () => (await title(page))?.fillGradient?.colors.length)
    .toBe(2);
  const colors = (await title(page))?.fillGradient?.colors;
  const angle = page.getByTestId('pptx-pane-fill-angle');
  await angle.fill('45');
  await angle.press('Enter');
  await expect
    .poll(async () => (await title(page))?.fillGradient)
    .toEqual({ colors, angle: 45 });
});

test('the Format pane tabs stay on one row for pictures', async ({ page }) => {
  await open(page);
  const deck = await outline(page);
  const index = deck.slides.findIndex((s) =>
    s.shapes.some((x) => x.kind === 'picture')
  );
  expect(index).toBeGreaterThanOrEqual(0);
  const picture = deck.slides[index].shapes.find((x) => x.kind === 'picture')!;
  await page.getByTestId('pptx-thumbnail').nth(index).click();
  const at = await screen(
    page,
    picture.x + picture.w / 2,
    picture.y + picture.h / 2
  );
  await page.mouse.click(at.x, at.y);
  await page.mouse.click(at.x, at.y, { button: 'right' });
  await page.getByRole('menuitem', { name: 'Format picture…' }).click();
  const tabs = pane(page).getByRole('radiogroup', { name: 'Format' });
  await expect(tabs.getByRole('radio')).toHaveCount(5);
  const labels = await boxes(
    [0, 1, 2, 3, 4].map((i) => tabs.getByRole('radio').nth(i).locator('..'))
  );
  expect(new Set(labels.map((b) => Math.round(b.y))).size).toBe(1);
  const frame = await tabs.boundingBox();
  expect(frame?.height).toBeLessThan(40);
});

test('Format background is a dialog showing the layout background the slide follows', async ({
  page,
}) => {
  await open(page);
  const before = (await outline(page)).slides[0].background;
  expect(before?.own).toBe(false);
  const empty = await screen(page, 480, 480);
  await page.mouse.click(empty.x, empty.y, { button: 'right' });
  await page.getByRole('menuitem', { name: 'Format background…' }).click();
  const dialog = page.getByTestId('pptx-background-dialog');
  await expect(dialog).toBeVisible();
  const follow = dialog.getByTestId('pptx-background-reset');
  await expect(follow.getByRole('checkbox')).toBeChecked();
  await expect(
    dialog.getByRole('radio', {
      name: before?.kind === 'gradient' ? 'Gradient' : 'Solid',
      exact: true,
    })
  ).toBeChecked();

  await dialog
    .getByRole('radio', { name: 'Gradient', exact: true })
    .locator('..')
    .click();
  await expect
    .poll(async () => (await outline(page)).slides[0].background)
    .toMatchObject({ kind: 'gradient', own: true });
  await expect(follow.getByRole('checkbox')).not.toBeChecked();

  // Follow the layout's background again, then close with Done.
  await follow.getByText("Follow the layout's background").click();
  await expect
    .poll(async () => (await outline(page)).slides[0].background?.own)
    .toBe(false);
  await dialog.getByTestId('pptx-background-done').click();
  await expect(dialog).toBeHidden();
});

test('with nothing selected the Format pane shows the slide background', async ({
  page,
}) => {
  await open(page);
  await formatTitle(page);
  // Clicking empty slide clears the selection; the pane stays and turns to
  // the slide's background, as PowerPoint's does.
  const empty = await screen(page, 480, 480);
  await page.mouse.click(empty.x, empty.y);
  await expect(pane(page).getByRole('heading')).toHaveText('Format background');
  const background = pane(page).getByTestId('pptx-pane-background');
  await expect(background).toBeVisible();
  await expect(
    background.getByTestId('pptx-background-reset').getByRole('checkbox')
  ).toBeChecked();
  await choose(page, 'Gradient');
  await expect
    .poll(async () => (await outline(page)).slides[0].background)
    .toMatchObject({ kind: 'gradient', own: true });

  // Selecting a shape brings its formatting back.
  const at = await screen(page, 480, 226);
  await page.mouse.click(at.x, at.y);
  await expect(pane(page).getByRole('heading')).toHaveText('Format shape');
  await expect(pane(page).getByTestId('pptx-pane-fill')).toBeVisible();
});

test.describe('on a phone', () => {
  test.use({
    viewport: { width: 393, height: 852 },
    isMobile: true,
    hasTouch: true,
  });

  test('a color picked in the pane sheet applies and keeps the sheet open', async ({
    page,
  }) => {
    await page.goto(
      `/?deck=${encodeURIComponent(KITCHEN_SINK)}&autosave=0&phone`
    );
    await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
    // A phone opens the deck to view; Edit turns editing on.
    await page.getByTestId('pptx-phone-edit').tap();
    await formatTitle(page);
    await choose(page, 'Solid');
    await expect.poll(async () => (await title(page))?.fillKind).toBe('solid');
    const before = (await title(page))?.fill;
    await page.getByTestId('pptx-pane-fill-color').tap();
    const swatches = page.locator(
      '[data-popper-positioner] button[aria-label]'
    );
    await expect(swatches.first()).toBeVisible();
    // A swatch other than the current color.
    const count = await swatches.count();
    let picked = false;
    for (let i = count - 1; i >= 0 && !picked; i--) {
      const swatch = swatches.nth(i);
      const label = await swatch.getAttribute('aria-label');
      if (!label || label === 'No color') continue;
      await swatch.tap();
      picked = true;
    }
    await expect.poll(async () => (await title(page))?.fill).not.toBe(before);
    await expect(pane(page)).toBeVisible();
  });
});
