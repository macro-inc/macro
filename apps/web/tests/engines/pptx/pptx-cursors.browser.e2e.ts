import { expect, type Locator, type Page, test } from '@playwright/test';

const KITCHEN_SINK = 'generated/kitchen-sink-financial.pptx';
// Slide 1's subtitle (ids and positions in points).
const SUBTITLE = { slide: 256, shape: 3, x: 144, y: 306, w: 672, h: 138 };

async function open(page: Page) {
  await page.goto(`/?deck=${encodeURIComponent(KITCHEN_SINK)}`);
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
  await expect(page.getByTestId('pptx-loading')).toHaveCount(0);
}

async function selectSubtitle(page: Page) {
  const stage = await page.getByTestId('pptx-stage').boundingBox();
  if (!stage) throw new Error('The stage is not visible.');
  const scale = stage.width / 960;
  await page.mouse.click(
    stage.x + (SUBTITLE.x + SUBTITLE.w / 2) * scale,
    stage.y + (SUBTITLE.y + SUBTITLE.h / 2) * scale
  );
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
}

const cursorOf = (locator: Locator) =>
  locator.evaluate((el) => getComputedStyle(el).cursor);

async function rotateSubtitle(page: Page, rotation: number) {
  await page.evaluate(
    ({ slide, shape, rotation }) =>
      window.pptxFixture.externalEdit([
        { op: 'setTransform', slide, shape, rotation },
      ]),
    { slide: SUBTITLE.slide, shape: SUBTITLE.shape, rotation }
  );
  await expect(page.getByTestId('fixture-notice')).toContainText(
    'made elsewhere'
  );
}

test('the rotation handle shows a rotate cursor, never the hand', async ({
  page,
}) => {
  await open(page);
  await selectSubtitle(page);
  const handle = page.getByTestId('pptx-rotate-handle');
  const cursor = await cursorOf(handle);
  expect(cursor).toContain('url(');
  expect(cursor).not.toContain('grab');
  expect(cursor).not.toBe('pointer');

  // The stage keeps it while the handle is dragged.
  const box = await handle.boundingBox();
  if (!box) throw new Error('The rotation handle is not visible.');
  await page.mouse.move(box.x + box.width / 2, box.y + box.height / 2);
  await page.mouse.down();
  await page.mouse.move(box.x + 80, box.y + 40, { steps: 6 });
  expect(await cursorOf(page.getByTestId('pptx-stage'))).toContain('url(');
  await page.mouse.up();
  expect(await cursorOf(page.getByTestId('pptx-stage'))).toBe('auto');
});

test('resize handles show arrows along their direction', async ({ page }) => {
  await open(page);
  await selectSubtitle(page);
  const expected = {
    n: 'ns-resize',
    s: 'ns-resize',
    e: 'ew-resize',
    w: 'ew-resize',
    nw: 'nwse-resize',
    se: 'nwse-resize',
    ne: 'nesw-resize',
    sw: 'nesw-resize',
  };
  for (const [handle, cursor] of Object.entries(expected))
    expect(await cursorOf(page.getByTestId(`pptx-handle-${handle}`))).toBe(
      cursor
    );

  // The stage keeps the handle's cursor while it is dragged.
  const se = await page.getByTestId('pptx-handle-se').boundingBox();
  if (!se) throw new Error('The resize handle is not visible.');
  await page.mouse.move(se.x + se.width / 2, se.y + se.height / 2);
  await page.mouse.down();
  await page.mouse.move(se.x + 60, se.y + 30, { steps: 6 });
  expect(await cursorOf(page.getByTestId('pptx-stage'))).toBe('nwse-resize');
  await page.mouse.up();
});

test('resize cursors turn with a rotated shape', async ({ page }) => {
  await open(page);
  await rotateSubtitle(page, 90);
  await selectSubtitle(page);
  expect(await cursorOf(page.getByTestId('pptx-handle-e'))).toBe('ns-resize');
  expect(await cursorOf(page.getByTestId('pptx-handle-n'))).toBe('ew-resize');
  expect(await cursorOf(page.getByTestId('pptx-handle-se'))).toBe(
    'nesw-resize'
  );
});
