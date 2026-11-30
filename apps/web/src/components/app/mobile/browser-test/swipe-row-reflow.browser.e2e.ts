import { expect, type Page, test } from '@playwright/test';

/**
 * A swipe row keeps the whole of what it holds when it narrows in place, as a
 * channel's touch timeline does when the phone turns from landscape to
 * portrait: WebKit kept a row whose grid item could shrink below its content
 * at its old height, and the message, centered in it, lost its author line and
 * its last lines. The row still folds away when a list drops it, and unfolds
 * when the list keeps it after all.
 */

// The first load transforms the app's modules, which can take most of a minute.
test.describe.configure({ timeout: 90_000 });

const PAGE = '/swipe-row-reflow.html';
const ROWS = ['short', 'long', 'medium'];

/**
 * How far each row cuts its message, top and bottom: the row and its swipe
 * content both hide what overflows them. Spare room around the message is 0.
 */
async function clipping(page: Page) {
  return page.evaluate((rows) => {
    return rows.map((id) => {
      const message = document.querySelector(`[data-testid="${id}-message"]`);
      const content = message?.closest('[data-swipe-content]');
      const row = message?.closest('[data-swipe-row]');
      if (!message || !content || !row)
        throw new Error(`${id} is not rendered`);
      const m = message.getBoundingClientRect();
      const boxes = [content, row].map((box) => box.getBoundingClientRect());
      return {
        id,
        top: Math.round(Math.max(0, ...boxes.map((box) => box.top - m.top))),
        bottom: Math.round(
          Math.max(0, ...boxes.map((box) => m.bottom - box.bottom))
        ),
      };
    });
  }, ROWS);
}

const UNCLIPPED = ROWS.map((id) => ({ id, top: 0, bottom: 0 }));

async function openRows(page: Page) {
  await page.goto(PAGE);
  await expect(page.getByTestId('long-message')).toBeVisible({
    timeout: 60_000,
  });
}

async function rotate(page: Page, width: number, height: number) {
  await page.setViewportSize({ width, height });
  await expect.poll(() => page.evaluate(() => window.innerWidth)).toBe(width);
}

test('a row that narrows in place keeps its whole message', async ({
  page,
}) => {
  await page.setViewportSize({ width: 844, height: 390 });
  await openRows(page);
  await expect.poll(() => clipping(page)).toEqual(UNCLIPPED);
  const landscape = await page.getByTestId('long-message').boundingBox();

  await rotate(page, 390, 844);
  // The message rewrapped onto more lines, so its row has to grow with it.
  const portrait = await page.getByTestId('long-message').boundingBox();
  expect(portrait?.height ?? 0).toBeGreaterThan(landscape?.height ?? 0);
  await expect.poll(() => clipping(page)).toEqual(UNCLIPPED);

  await rotate(page, 844, 390);
  await expect.poll(() => clipping(page)).toEqual(UNCLIPPED);
});

/**
 * The long row's height on every frame, from the moment the list folds or
 * unfolds it until the height reaches `end` (or two seconds pass). With
 * `again`, the list asks for the same change once more on the third frame.
 */
async function heightsUntil(
  page: Page,
  change: 'collapseRow' | 'expandRow',
  end: number,
  again = false
) {
  return page.evaluate(
    async ({ name, end, again }) => {
      const row = document.querySelector<HTMLElement>(
        '[data-testid="long"] [data-swipe-row]'
      );
      const act = window[name];
      if (!row || !act) throw new Error('fixture not ready');
      const height = () => row.getBoundingClientRect().height;
      const heights = [height()];
      const settled = Promise.resolve(act('long'));
      const start = performance.now();
      while (
        Math.abs(height() - end) >= 0.5 &&
        performance.now() - start < 2_000
      ) {
        await new Promise(requestAnimationFrame);
        heights.push(height());
        if (again && heights.length === 4) await act('long');
      }
      await settled;
      return heights;
    },
    { name: change, end, again }
  );
}

/**
 * The row moves the whole way in steps: at least three different heights
 * between open and folded, always toward `end`, none more than half the row.
 */
function expectSlide(heights: number[], full: number, end: number) {
  const partway = heights.filter((h) => h > 0.5 && h < full - 0.5);
  expect(new Set(partway).size).toBeGreaterThanOrEqual(3);
  const steps = heights.slice(1).map((h, i) => h - (heights[i] ?? h));
  const toward = end === 0 ? -1 : 1;
  for (const step of steps) {
    expect(step * toward).toBeGreaterThanOrEqual(-0.5);
    expect(Math.abs(step)).toBeLessThan(full / 2);
  }
  expect(heights.at(-1)).toBeCloseTo(end, 0);
}

test('a row folds away and unfolds again over frames', async ({ page }) => {
  await openRows(page);
  const full =
    (await page.getByTestId('long').locator('[data-swipe-row]').boundingBox())
      ?.height ?? 0;
  expect(full).toBeGreaterThan(0);

  expectSlide(await heightsUntil(page, 'collapseRow', 0), full, 0);

  // A list that keeps the row after all slides it open, not in one jump.
  expectSlide(await heightsUntil(page, 'expandRow', full), full, full);
  await expect.poll(() => clipping(page)).toEqual(UNCLIPPED);

  // Two list actions that each keep the row leave it sliding open.
  expectSlide(await heightsUntil(page, 'collapseRow', 0), full, 0);
  expectSlide(await heightsUntil(page, 'expandRow', full, true), full, full);
  await expect.poll(() => clipping(page)).toEqual(UNCLIPPED);
});
