import { expect, type Page, test } from '@playwright/test';

const KITCHEN_SINK = 'generated/kitchen-sink-financial.pptx';

async function open(page: Page) {
  await page.goto(`/?deck=${encodeURIComponent(KITCHEN_SINK)}`);
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
  await expect(page.getByTestId('pptx-loading')).toHaveCount(0);
}

/** Zooms in far enough that the slide scrolls, and centers it. */
async function zoomIn(page: Page) {
  await page.getByLabel('Zoom', { exact: true }).fill('300');
  const host = page.getByTestId('pptx-stage-host');
  await host.evaluate((el) => {
    el.scrollLeft = (el.scrollWidth - el.clientWidth) / 2;
    el.scrollTop = (el.scrollHeight - el.clientHeight) / 2;
  });
  return host;
}

const scrollOf = (page: Page) =>
  page
    .getByTestId('pptx-stage-host')
    .evaluate((el) => ({ x: el.scrollLeft, y: el.scrollTop }));

const cursorOf = (page: Page, testId: string) =>
  page.getByTestId(testId).evaluate((el) => getComputedStyle(el).cursor);

async function stageCenter(page: Page) {
  const box = await page.getByTestId('pptx-stage-host').boundingBox();
  if (!box) throw new Error('The stage is not visible.');
  return { x: box.x + box.width / 2, y: box.y + box.height / 2 };
}

test('a middle-button drag pans the stage without selecting', async ({
  page,
}) => {
  await open(page);
  await zoomIn(page);
  const before = await scrollOf(page);
  const at = await stageCenter(page);
  // A middle press must not start the browser's autoscroll, which a
  // mousedown left to its default would: the pan prevents the pointerdown,
  // so no mousedown follows, or one that does is prevented too.
  await page.evaluate(() => {
    document.addEventListener(
      'mousedown',
      (e) => {
        if (e.button === 1)
          document.body.dataset.middleDefault = String(!e.defaultPrevented);
      },
      { once: true }
    );
  });
  await page.mouse.move(at.x, at.y);
  await page.mouse.down({ button: 'middle' });
  expect(
    await page.locator('body').getAttribute('data-middle-default')
  ).not.toBe('true');
  expect(await cursorOf(page, 'pptx-stage-host')).toBe('grabbing');
  await page.mouse.move(at.x - 120, at.y - 80, { steps: 6 });
  await page.mouse.up({ button: 'middle' });
  const after = await scrollOf(page);
  expect(after.x - before.x).toBeCloseTo(120, -1);
  expect(after.y - before.y).toBeCloseTo(80, -1);
  await expect(page.getByTestId('pptx-selection')).toHaveCount(0);
  await expect(page.getByTestId('pptx-marquee')).toHaveCount(0);
  expect(await cursorOf(page, 'pptx-stage-host')).toBe('auto');
});

test('Space and a left drag pan the stage', async ({ page }) => {
  await open(page);
  await zoomIn(page);
  await page.getByTestId('pptx-stage').focus();
  const before = await scrollOf(page);
  const at = await stageCenter(page);
  await page.keyboard.down(' ');
  expect(await cursorOf(page, 'pptx-stage')).toBe('grab');
  await page.mouse.move(at.x, at.y);
  await page.mouse.down();
  expect(await cursorOf(page, 'pptx-stage')).toBe('grabbing');
  await page.mouse.move(at.x + 100, at.y + 60, { steps: 6 });
  await page.mouse.up();
  await page.keyboard.up(' ');
  const after = await scrollOf(page);
  expect(before.x - after.x).toBeCloseTo(100, -1);
  expect(before.y - after.y).toBeCloseTo(60, -1);
  await expect(page.getByTestId('pptx-selection')).toHaveCount(0);
  await expect(page.getByTestId('pptx-marquee')).toHaveCount(0);
  expect(await cursorOf(page, 'pptx-stage')).toBe('auto');
});

test('Space still types a space while editing text', async ({ page }) => {
  await open(page);
  const stage = await page.getByTestId('pptx-stage').boundingBox();
  if (!stage) throw new Error('The stage is not visible.');
  const scale = stage.width / 960;
  // Slide 1's title.
  await page.mouse.dblclick(
    stage.x + (72 + 408) * scale,
    stage.y + (168 + 58) * scale
  );
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
  // Collapse the word the double-click selected, then type after it.
  await page.keyboard.press('ArrowRight');
  await page.keyboard.type(' now');
  await expect
    .poll(() =>
      page.evaluate(async () => {
        const deck = await window.pptxFixture.engine()?.outline();
        return deck?.slides[0].shapes.find((s) => s.id === 2)?.paragraphs?.[0]
          ?.text;
      })
    )
    .toContain(' now');
});

test('Space with a text shape selected arms panning without typing', async ({
  page,
}) => {
  await open(page);
  const stage = await page.getByTestId('pptx-stage').boundingBox();
  if (!stage) throw new Error('The stage is not visible.');
  const scale = stage.width / 960;
  // Select slide 1's title without editing it.
  await page.mouse.click(
    stage.x + (72 + 408) * scale,
    stage.y + (168 + 58) * scale
  );
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
  const title = () =>
    page.evaluate(async () => {
      const deck = await window.pptxFixture.engine()?.outline();
      return deck?.slides[0].shapes.find((s) => s.id === 2)?.paragraphs?.[0]
        ?.text;
    });
  const before = await title();
  await page.keyboard.down(' ');
  expect(await cursorOf(page, 'pptx-stage')).toBe('grab');
  await page.keyboard.up(' ');
  await expect(page.getByTestId('pptx-caret')).toHaveCount(0);
  expect(await title()).toBe(before);
});

test('letting go of the middle button ends the pan while the left stays down', async ({
  page,
}) => {
  await open(page);
  await zoomIn(page);
  const at = await stageCenter(page);
  await page.mouse.move(at.x, at.y);
  await page.mouse.down({ button: 'middle' });
  await page.mouse.down({ button: 'left' });
  await page.mouse.up({ button: 'middle' });
  const before = await scrollOf(page);
  await page.mouse.move(at.x - 120, at.y - 80, { steps: 6 });
  expect(await scrollOf(page)).toEqual(before);
  await page.mouse.up({ button: 'left' });
});
