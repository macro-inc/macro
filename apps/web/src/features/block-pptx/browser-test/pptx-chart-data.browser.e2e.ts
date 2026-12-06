import { expect, type Page, test } from '@playwright/test';

const CHARTS = 'generated/charts-basic.pptx';

function outline(page: Page) {
  return page.evaluate(async () => {
    const engine = window.pptxFixture.engine();
    if (!engine) throw new Error('No presentation is open.');
    return engine.outline();
  });
}

/** The first chart of `kind` (any kind: the first slide's first chart). */
async function chartOfKind(page: Page, kind?: string) {
  const deck = await outline(page);
  for (const [slide, s] of deck.slides.entries()) {
    const shape = s.shapes.find(
      (x) => x.kind === 'chart' && (!kind || x.chart?.kind === kind)
    );
    if (shape?.chart) return { deck, shape, chart: shape.chart, slide };
  }
  throw new Error(`No ${kind ?? ''} chart.`);
}

async function firstChart(page: Page) {
  const deck = await outline(page);
  const shape = deck.slides[0].shapes.find((s) => s.kind === 'chart');
  if (!shape?.chart) throw new Error('The first slide has no chart.');
  return { deck, shape, chart: shape.chart };
}

/** Opens a chart's data grid from its context menu: the first chart of
 * `deck`'s first slide, or of the slide holding a chart of `kind`. */
async function openChartData(page: Page, deckName = CHARTS, kind?: string) {
  await page.goto(`/?deck=${encodeURIComponent(deckName)}&autosave=0`);
  await showChartData(page, kind);
}

/** Opens the data grid of the open deck's first chart (of `kind`). */
async function showChartData(page: Page, kind?: string) {
  await expect(page.getByTestId('pptx-editor')).toBeVisible();
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
  const { deck, shape, slide } = await chartOfKind(page, kind);
  if (slide > 0) {
    await page.getByTestId('pptx-thumbnail').nth(slide).click();
    await expect(page.getByTestId('pptx-thumbnail').nth(slide)).toHaveAttribute(
      'aria-current',
      'true'
    );
  }
  const box = await page.getByTestId('pptx-stage').boundingBox();
  if (!box) throw new Error('The stage is not visible.');
  const scale = box.width / deck.width;
  await page.mouse.click(
    box.x + (shape.x + shape.w / 2) * scale,
    box.y + (shape.y + shape.h / 2) * scale,
    { button: 'right' }
  );
  await page.getByRole('menuitem', { name: 'Edit data…' }).click();
  await expect(page.getByTestId('pptx-chart-data')).toBeVisible();
  await expect(page.getByRole('grid')).toBeFocused();
}

/** Types into one cell of the data grid. */
async function typeIn(page: Page, address: string, text: string) {
  await page.locator(`[data-address="${address}"]`).click();
  await page.keyboard.type(text);
  await page.keyboard.press('Enter');
}

/** The cell after the end of a one-column or one-row range (`A2:A5` → `A6`). */
function after(range: string, down: boolean) {
  const end = range.split(':').at(-1) ?? range;
  const [, letters, digits] = /^([A-Z]+)(\d+)$/.exec(end) ?? [];
  if (!letters || !digits) throw new Error(`Bad range ${range}`);
  return down
    ? `${letters}${Number(digits) + 1}`
    : `${String.fromCharCode(letters.charCodeAt(0) + 1)}${digits}`;
}

test('edits a chart through its workbook, live, in one undo step', async ({
  page,
}) => {
  await openChartData(page);
  const { chart: before } = await firstChart(page);
  const ranges = before.data?.ranges;
  if (!ranges?.categories) throw new Error('The chart reads no cells.');
  const firstValue = ranges.series[0].values.split(':')[0];
  // The chart redraws as each cell is committed: no Apply.
  await typeIn(page, firstValue, '12.5');
  await expect
    .poll(async () => (await firstChart(page)).chart.series[0].values[0])
    .toBe(12.5);

  // A category typed just past the data extends every series.
  const down = /^([A-Z]+)\d+:\1\d+$/.test(ranges.categories);
  await typeIn(page, after(ranges.categories, down), 'Q5');
  await expect
    .poll(async () => (await firstChart(page)).chart.categories.length)
    .toBe(before.categories.length + 1);
  await expect
    .poll(async () => (await firstChart(page)).chart.categories.at(-1))
    .toBe('Q5');

  // Closing ends the step: one undo puts the chart back.
  await page.getByTestId('pptx-chart-data-close').click();
  await expect(page.getByTestId('pptx-chart-data')).not.toBeAttached();
  await page.getByTestId('pptx-stage').focus();
  await page.keyboard.press('ControlOrMeta+z');
  await expect
    .poll(async () => {
      const { chart } = await firstChart(page);
      return [chart.categories, chart.series[0].values];
    })
    .toEqual([before.categories, before.series[0].values]);
});

test('keeps the deck shortcuts out of the grid', async ({ page }) => {
  await openChartData(page);
  const { shape } = await firstChart(page);
  // Delete clears the cell, not the selected chart.
  await page.locator('[data-address="B2"]').click();
  await page.keyboard.press('Delete');
  await expect
    .poll(async () =>
      (await outline(page)).slides[0].shapes.some((s) => s.id === shape.id)
    )
    .toBe(true);
  await expect(page.getByRole('grid')).toBeFocused();
});

test("edits a scatter chart's x and y values in the grid", async ({ page }) => {
  await openChartData(page, 'generated/charts-advanced.pptx', 'scatter');
  const { chart } = await chartOfKind(page, 'scatter');
  const ranges = chart.data?.ranges;
  const x = ranges?.series[0].x;
  if (!ranges || !x) throw new Error('The scatter chart reads no x cells.');
  await typeIn(page, x.split(':')[0], '0.5');
  await typeIn(page, ranges.series[0].values.split(':')[0], '42');
  await expect
    .poll(async () => {
      const s = (await chartOfKind(page, 'scatter')).chart.series[0];
      return [s.x?.[0], s.values[0]];
    })
    .toEqual([0.5, 42]);
});

test('grid edits, formulas included, are saved into the file', async ({
  page,
}) => {
  await openChartData(page);
  const { chart: before } = await firstChart(page);
  const ranges = before.data?.ranges;
  if (!ranges?.categories) throw new Error('The chart reads no cells.');
  const values = ranges.series[0].values.split(':');
  const down = /^([A-Z]+)\d+:\1\d+$/.test(ranges.categories);
  const second = down
    ? values[0].replace(/\d+$/, (n) => String(Number(n) + 1))
    : `${String.fromCharCode(values[0].charCodeAt(0) + 1)}${values[0].replace(/^[A-Z]+/, '')}`;
  await typeIn(page, values[0], '12.5');
  await typeIn(page, second, '=2*3');
  await typeIn(page, after(ranges.categories, down), 'Q5');
  await expect
    .poll(async () => {
      const { chart } = await firstChart(page);
      return [chart.series[0].values.slice(0, 2), chart.categories.at(-1)];
    })
    .toEqual([[12.5, 6], 'Q5']);
  await page.getByTestId('pptx-chart-data-close').click();

  // Save, then open the saved file as a new deck.
  await page.getByTestId('pptx-save-state').click();
  await expect
    .poll(() => page.evaluate(() => window.pptxFixture.saves()))
    .toBe(1);
  const bytes = await page.evaluate(() =>
    Array.from(window.pptxFixture.saved() ?? [])
  );
  await page.getByTestId('fixture-open').setInputFiles({
    name: 'saved.pptx',
    mimeType:
      'application/vnd.openxmlformats-officedocument.presentationml.presentation',
    buffer: Buffer.from(bytes),
  });
  await expect(page.getByText('saved.pptx', { exact: true })).toBeVisible();
  await expect(page.getByTestId('pptx-editor')).toBeVisible();
  await expect
    .poll(async () => {
      const { chart } = await firstChart(page);
      return [
        chart.series[0].values.slice(0, 2),
        chart.categories.length,
        chart.categories.at(-1),
      ];
    })
    .toEqual([[12.5, 6], before.categories.length + 1, 'Q5']);

  // The workbook kept the cells, the formula as a formula.
  const { chart: reopened } = await firstChart(page);
  expect(reopened.data?.ranges.categories).toBe(
    `${ranges.categories.split(':')[0]}:${after(ranges.categories, down)}`
  );
  await showChartData(page);
  await expect(page.locator(`[data-address="${values[0]}"]`)).toHaveText(
    '12.5'
  );
  await expect(page.locator(`[data-address="${second}"]`)).toHaveText('6.0');
  // Editing the cell shows the formula, not its result.
  await page.locator(`[data-address="${second}"]`).dblclick();
  await expect(page.locator('textarea:focus')).toHaveValue('=2*3');
});

/** Runs a row or column header's context-menu item in the data grid. */
async function headerMenu(
  page: Page,
  role: 'rowheader' | 'columnheader',
  name: string,
  item: RegExp
) {
  await page
    .getByTestId('pptx-chart-data')
    .getByRole(role)
    .filter({ hasText: new RegExp(`^${name}$`) })
    .click({ button: 'right' });
  await page.getByRole('menuitem', { name: item }).click();
}

test("inserting and deleting rows and columns moves the chart's ranges", async ({
  page,
}) => {
  await openChartData(page);
  const ranges = async () => (await firstChart(page)).chart.data?.ranges;
  const shape = async () => {
    const { chart } = await firstChart(page);
    return {
      categories: chart.categories.length,
      series: chart.series.length,
      ranges: chart.data?.ranges,
    };
  };
  const original = await shape();
  expect(original.ranges).toEqual({
    categories: 'A2:A5',
    series: [
      { name: 'B1', values: 'B2:B5' },
      { name: 'C1', values: 'C2:C5' },
    ],
  });

  // A row inserted inside the data adds a category to every range.
  await headerMenu(page, 'rowheader', '3', /^Insert .*above$/);
  await expect.poll(ranges).toEqual({
    categories: 'A2:A6',
    series: [
      { name: 'B1', values: 'B2:B6' },
      { name: 'C1', values: 'C2:C6' },
    ],
  });
  await expect
    .poll(async () => (await shape()).categories)
    .toBe(original.categories + 1);
  await headerMenu(page, 'rowheader', '3', /^Delete /);
  await expect.poll(shape).toEqual(original);

  // A column inserted before the series moves them right.
  await headerMenu(page, 'columnheader', 'B', /^Insert .*left$/);
  await expect.poll(ranges).toEqual({
    categories: 'A2:A5',
    series: [
      { name: 'C1', values: 'C2:C5' },
      { name: 'D1', values: 'D2:D5' },
    ],
  });
  await headerMenu(page, 'columnheader', 'B', /^Delete /);
  await expect.poll(shape).toEqual(original);

  // A series typed into the next column joins the chart.
  await typeIn(page, 'D1', 'Forecast');
  await typeIn(page, 'D2', '7');
  await expect
    .poll(async () => {
      const { chart } = await firstChart(page);
      return [chart.series.length, chart.series.at(-1)?.values[0]];
    })
    .toEqual([original.series + 1, 7]);
  await expect
    .poll(async () => (await ranges())?.series.at(-1))
    .toEqual({ name: 'D1', values: 'D2:D5' });
});

test("edits a bubble chart's sizes in the grid", async ({ page }) => {
  await openChartData(page, 'generated/charts-advanced.pptx', 'bubble');
  const { chart } = await chartOfKind(page, 'bubble');
  const sizes = chart.data?.ranges.series[0].sizes;
  if (!sizes) throw new Error('The bubble chart reads no size cells.');
  await typeIn(page, sizes.split(':')[0], '9');
  await expect
    .poll(
      async () => (await chartOfKind(page, 'bubble')).chart.series[0].sizes?.[0]
    )
    .toBe(9);
});

test('undoing a deleted series in the grid brings back its plot', async ({
  page,
}) => {
  await page.goto(`/?deck=${encodeURIComponent(CHARTS)}&autosave=0`);
  await expect(page.getByTestId('pptx-editor')).toBeVisible();
  await page.getByTestId('pptx-tab-insert').click();
  await page.getByTestId('pptx-insert-chart').click();
  await page.getByTestId('pptx-chart-column-clustered').click();
  await expect(page.getByTestId('pptx-chart-data')).toBeVisible();
  await page.getByTestId('pptx-chart-data-close').click();
  const chart = async () =>
    (await outline(page)).slides[0].shapes.findLast((s) => s.kind === 'chart')
      ?.chart;
  // Series 2 (column C) becomes a line: a column + line combination.
  await page.getByTestId('pptx-tab-chart-design').click();
  await page.getByTestId('pptx-chart-combo-open').click();
  await page.getByTestId('pptx-chart-combo-1-line').click();
  const plotOf = async (name: string) => {
    const c = await chart();
    const series = c?.series.find((s) => s.name === name);
    return series && c?.plots[series.plot]?.kind;
  };
  await expect.poll(() => plotOf('Series 2')).toBe('line');
  await page.keyboard.press('Escape');

  await page.getByTestId('pptx-chart-edit-data').click();
  await expect(page.getByRole('grid')).toBeFocused();
  await headerMenu(page, 'columnheader', 'C', /^Delete /);
  await expect
    .poll(async () => (await chart())?.series.map((s) => s.name))
    .toEqual(['Series 1', 'Series 3']);

  // The grid's Undo restores the series as it was: a line, not a copy of
  // a column series.
  await page.getByRole('grid').focus();
  await page.keyboard.press('ControlOrMeta+z');
  await expect
    .poll(async () => (await chart())?.series.map((s) => s.name))
    .toEqual(['Series 1', 'Series 2', 'Series 3']);
  expect(await plotOf('Series 2')).toBe('line');
  expect(await plotOf('Series 1')).toBe('column');

  // Redo in the reopened grid deletes it again.
  await expect(page.getByRole('grid')).toBeFocused();
  await page.keyboard.press('ControlOrMeta+Shift+z');
  await expect
    .poll(async () => (await chart())?.series.map((s) => s.name))
    .toEqual(['Series 1', 'Series 3']);
});

/** Right-clicks the middle of a chart on the current slide. */
async function rightClickChart(
  page: Page,
  deck: { width: number },
  shape: { x: number; y: number; w: number; h: number }
) {
  const box = await page.getByTestId('pptx-stage').boundingBox();
  if (!box) throw new Error('The stage is not visible.');
  const scale = box.width / deck.width;
  await page.mouse.click(
    box.x + (shape.x + shape.w / 2) * scale,
    box.y + (shape.y + shape.h / 2) * scale,
    { button: 'right' }
  );
}

test('a chart without workbook cells edits in the simple dialog, keeping untouched digits', async ({
  page,
}) => {
  // This deck's charts carry their values but no embedded workbook.
  await page.goto(
    `/?deck=${encodeURIComponent('generated/lo-roundtrip-kitchen-sink.pptx')}&autosave=0`
  );
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
  const chartOn = async () => {
    const deck = await outline(page);
    const shape = deck.slides[6].shapes.find((s) => s.kind === 'chart');
    if (!shape?.chart) throw new Error('Slide 7 has no chart.');
    return { deck, shape, chart: shape.chart, slideId: deck.slides[6].id };
  };
  const { chart, shape, slideId } = await chartOn();
  expect(chart.editable).toBe(true);
  expect(chart.data).toBeUndefined();
  // A stored value with binary float noise, as files often hold.
  const noisy = 6.478000000000002;
  await page.evaluate(
    ({ slide, shape, categories, series }) =>
      window.pptxFixture.externalEdit([
        { op: 'setChartData', slide, shape, categories, series },
      ]),
    {
      slide: slideId,
      shape: shape.id,
      categories: chart.categories,
      series: chart.series.map((s, i) => ({
        name: s.name,
        values: s.values.map((v, j) => (i === 0 && j === 0 ? noisy : v)),
      })),
    }
  );
  await expect
    .poll(async () => (await chartOn()).chart.series[0].values[0])
    .toBe(noisy);

  await page.getByTestId('pptx-thumbnail').nth(6).click();
  const { deck: shown, shape: target } = await chartOn();
  await rightClickChart(page, shown, target);
  await page.getByRole('menuitem', { name: 'Edit data…' }).click();
  const dialog = page.getByTestId('pptx-chart-data');
  await expect(dialog).toBeVisible();
  // No spreadsheet grid: the simple table, showing 15 significant digits.
  await expect(page.getByRole('grid')).toHaveCount(0);
  await expect(page.getByTestId('pptx-chart-cell-1-1')).toHaveValue('6.478');
  await page.getByTestId('pptx-chart-cell-2-1').fill('31.25');
  await page.getByTestId('pptx-chart-apply').click();
  await expect(dialog).toBeHidden();
  await expect
    .poll(async () => (await chartOn()).chart.series[0].values.slice(0, 2))
    .toEqual([noisy, 31.25]);
});

test('viewers cannot open a chart’s data', async ({ page }) => {
  await page.goto(`/?deck=${encodeURIComponent(CHARTS)}&readonly`);
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
  const { deck, shape } = await firstChart(page);
  await rightClickChart(page, deck, shape);
  await expect(
    page.getByRole('menuitem', { name: 'Edit data…' })
  ).toBeDisabled();
  await page.keyboard.press('Escape');
  await expect(page.getByTestId('pptx-chart-data')).toHaveCount(0);
});
