import { expect, type Page, test } from '@playwright/test';

async function open(page: Page, query = 'wrap=1') {
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.goto(`/tests/ui/database/grid.html?${query}`);
  await expect(page.getByRole('grid', { name: 'Tasks' })).toBeVisible();
  await page.evaluate(() => document.fonts.ready);
}

/** How far the next row starts below this one's bottom: 0 when they abut. */
function gapBelow(page: Page, rowId: string, nextId: string) {
  return page.evaluate(
    ([id, next]) => {
      const box = (rowId: string) =>
        document
          .querySelector(`[data-grid-row-id="${rowId}"]`)!
          .getBoundingClientRect();
      return Math.round(box(next).top - box(id).bottom);
    },
    [rowId, nextId]
  );
}

function rowHeight(page: Page, rowId: string) {
  return page
    .locator(`[data-grid-row-id="${rowId}"]`)
    .evaluate((row) => row.getBoundingClientRect().height);
}

test('a wrapped text column shows its whole value, and its menu turns wrapping off', async ({
  page,
}, testInfo) => {
  await open(page);
  // Row 3's note is longer than its column; row 2's fits on one line.
  const oneLine = await rowHeight(page, 'row-2');
  await expect.poll(() => rowHeight(page, 'row-3')).toBeGreaterThan(oneLine);
  // The rows below move down to make room.
  await expect.poll(() => gapBelow(page, 'row-3', 'row-4')).toBe(0);
  await page.screenshot({ path: testInfo.outputPath('wrapped.png') });

  await page.getByRole('button', { name: 'Notes column menu' }).click();
  await page.getByRole('menuitem', { name: "Don't wrap text" }).click();
  await expect.poll(() => rowHeight(page, 'row-3')).toBe(oneLine);
  await expect.poll(() => gapBelow(page, 'row-3', 'row-4')).toBe(0);
  await page.screenshot({ path: testInfo.outputPath('unwrapped.png') });

  await page.getByRole('button', { name: 'Notes column menu' }).click();
  await page.getByRole('menuitem', { name: 'Wrap text' }).click();
  await expect.poll(() => rowHeight(page, 'row-3')).toBeGreaterThan(oneLine);
});

test('a row made tall by wrapping pills keeps the rows below clear', async ({
  page,
}) => {
  // No text wraps: the Tags column's pills alone make row 3 taller.
  await open(page, 'tags=1');
  const oneLine = await rowHeight(page, 'row-2');
  await expect.poll(() => rowHeight(page, 'row-3')).toBeGreaterThan(oneLine);
  await expect.poll(() => gapBelow(page, 'row-3', 'row-4')).toBe(0);

  // A tall first row sets no height for the rows below it.
  await open(page, 'tags=1&longRow=0');
  await expect.poll(() => gapBelow(page, 'row-0', 'row-1')).toBe(0);
  await expect.poll(() => gapBelow(page, 'row-1', 'row-2')).toBe(0);
});

/** The height of every row together, measured or estimated. */
function totalHeight(page: Page) {
  return page
    .locator('[data-grid-row-id]')
    .first()
    .evaluate((row) => row.parentElement!.getBoundingClientRect().height);
}

test('a wrapped first row does not make the rows not yet measured tall', async ({
  page,
}) => {
  await open(page, 'wrap=1&longRow=0&rows=300');
  const oneLine = await rowHeight(page, 'row-1');
  const tall = await rowHeight(page, 'row-0');
  expect(tall).toBeGreaterThan(oneLine);
  await expect
    .poll(async () =>
      Math.abs((await totalHeight(page)) - (tall + 299 * oneLine))
    )
    .toBeLessThan(2);
});

test('turning wrapping off resizes rows scrolled out of view', async ({
  page,
}) => {
  await open(page, 'wrap=1&rows=300');
  const oneLine = await rowHeight(page, 'row-2');
  await expect.poll(() => rowHeight(page, 'row-3')).toBeGreaterThan(oneLine);
  // Far enough down that the wrapped row unmounts.
  await page.getByRole('grid', { name: 'Tasks' }).hover();
  for (let step = 0; step < 10; step++) await page.mouse.wheel(0, 1000);
  await expect(page.locator('[data-grid-row-id="row-3"]')).toHaveCount(0);

  await page.getByRole('button', { name: 'Notes column menu' }).click();
  await page.getByRole('menuitem', { name: "Don't wrap text" }).click();
  await expect
    .poll(async () => Math.abs((await totalHeight(page)) - 300 * oneLine))
    .toBeLessThan(2);
});
