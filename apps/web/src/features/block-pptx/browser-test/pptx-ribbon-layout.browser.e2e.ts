import { expect, type Page, test } from '@playwright/test';

const KITCHEN_SINK = 'generated/kitchen-sink-financial.pptx';
/** Slide 1's title (shape 2) and logo (picture 5), in slide points. */
const TITLE = { x: 480, y: 226 };
const LOGO = { x: 478.8, y: 104.4 };

/**
 * A 1440px-wide window at 100%, 140% and 200% browser zoom (which narrows the
 * CSS viewport by the zoom), and a narrow split.
 */
const WIDTHS = [1440, Math.round(1440 / 1.4), 1440 / 2, 560];

interface Problem {
  tab: string;
  width: number;
  problem: string;
}

async function open(page: Page) {
  await page.setViewportSize({ width: WIDTHS[0], height: 900 });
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
async function screen(page: Page, at: { x: number; y: number }) {
  const box = await page.getByTestId('pptx-stage').boundingBox();
  if (!box) throw new Error('The stage is not visible.');
  const scale = box.width / (await outline(page)).width;
  return { x: box.x + at.x * scale, y: box.y + at.y * scale };
}

async function select(page: Page, at: { x: number; y: number }) {
  const point = await screen(page, at);
  await page.mouse.click(point.x, point.y);
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
}

/**
 * Lays out the open tab's row and lists what is wrong with it: a control whose
 * content spills out of its box, an icon with no width, two controls drawn
 * over each other, or a control starting before the row does.
 */
function rowProblems(page: Page) {
  return page.evaluate(() => {
    const row = document.querySelector<HTMLElement>(
      '[data-testid="pptx-ribbon-row"]'
    );
    if (!row) return ['no ribbon row'];
    row.scrollLeft = 0;
    const controls = [
      ...row.querySelectorAll<HTMLElement>('button, input, select'),
    ].filter((el) => {
      const box = el.getBoundingClientRect();
      return box.width > 0 && box.height > 0;
    });
    const name = (el: HTMLElement) =>
      el.getAttribute('aria-label') ||
      el.getAttribute('data-testid') ||
      el.textContent?.trim() ||
      el.tagName;
    const problems: string[] = [];
    const rowBox = row.getBoundingClientRect();
    const boxes = controls.map((el) => ({
      el,
      box: el.getBoundingClientRect(),
    }));
    for (const { el, box } of boxes) {
      if (box.left < rowBox.left - 0.5)
        problems.push(`${name(el)} starts before the row`);
      for (const icon of el.querySelectorAll('svg'))
        if (icon.getBoundingClientRect().width === 0)
          problems.push(`${name(el)} draws its icon 0px wide`);
      if (el.tagName === 'BUTTON' && el.scrollWidth > el.clientWidth + 1)
        problems.push(
          `${name(el)} spills out of its box (${el.scrollWidth} > ${el.clientWidth})`
        );
    }
    for (let i = 0; i < boxes.length; i++) {
      for (let j = i + 1; j < boxes.length; j++) {
        const a = boxes[i];
        const b = boxes[j];
        if (a.el.contains(b.el) || b.el.contains(a.el)) continue;
        const w =
          Math.min(a.box.right, b.box.right) - Math.max(a.box.left, b.box.left);
        const h =
          Math.min(a.box.bottom, b.box.bottom) - Math.max(a.box.top, b.box.top);
        if (w > 1 && h > 1)
          problems.push(`${name(a.el)} overlaps ${name(b.el)} by ${w}px`);
      }
    }
    return problems;
  });
}

/**
 * Presses Escape until the selection's contextual tab has gone (a table cell
 * needs two: the cell, then the table), so the next step lists only its own.
 */
async function leave(page: Page, tab: string) {
  await expect(async () => {
    await page.keyboard.press('Escape');
    await expect(page.getByTestId(tab)).toBeHidden({ timeout: 1_000 });
  }).toPass();
}

/** Checks every tab the ribbon shows now, at every width. */
async function checkEveryTab(page: Page): Promise<Problem[]> {
  const found: Problem[] = [];
  const tabs = page.getByRole('tablist', { name: 'Ribbon' }).getByRole('tab');
  const ids = await tabs.evaluateAll((els) =>
    els.map((el) => el.getAttribute('data-testid') ?? '')
  );
  for (const id of ids) {
    await page.setViewportSize({ width: WIDTHS[0], height: 900 });
    // A contextual tab can leave as the selection settles.
    if ((await page.getByTestId(id).count()) === 0) continue;
    await page.getByTestId(id).click();
    for (const width of WIDTHS) {
      await page.setViewportSize({ width, height: 900 });
      // Let the resize observer settle the compact mode.
      await page.evaluate(
        () =>
          new Promise((done) =>
            requestAnimationFrame(() => requestAnimationFrame(done))
          )
      );
      for (const problem of await rowProblems(page))
        found.push({ tab: id, width, problem });
    }
  }
  return found;
}

test('ribbon controls never overlap, on any tab, at any width', async ({
  page,
}) => {
  test.setTimeout(240_000);
  await open(page);
  const problems = await checkEveryTab(page);

  // Contextual tabs: text, a picture, a table, a chart, an equation, SmartArt.
  await select(page, TITLE);
  await expect(page.getByTestId('pptx-tab-shape-format')).toBeVisible();
  problems.push(...(await checkEveryTab(page)));
  await leave(page, 'pptx-tab-shape-format');
  await select(page, LOGO);
  await expect(page.getByTestId('pptx-tab-picture-format')).toBeVisible();
  problems.push(...(await checkEveryTab(page)));
  await leave(page, 'pptx-tab-picture-format');

  await page.setViewportSize({ width: WIDTHS[0], height: 900 });
  const tableSlide = (await outline(page)).slides.findIndex((s) =>
    s.shapes.some((shape) => shape.kind === 'table')
  );
  await page.getByTestId('pptx-thumbnail').nth(tableSlide).click();
  const table = (await outline(page)).slides[tableSlide].shapes.find(
    (s) => s.kind === 'table'
  );
  if (!table) throw new Error('The deck has no table.');
  await select(page, { x: table.x + 4, y: table.y + 4 });
  await expect(page.getByTestId('pptx-tab-table-layout')).toBeVisible();
  problems.push(...(await checkEveryTab(page)));
  await leave(page, 'pptx-tab-table-layout');
  await page.getByTestId('pptx-thumbnail').nth(0).click();

  await page.setViewportSize({ width: WIDTHS[0], height: 900 });
  await page.getByTestId('pptx-tab-insert').click();
  await page.getByTestId('pptx-insert-chart').click();
  await page.getByTestId('pptx-chart-column-clustered').click();
  await page.getByTestId('pptx-chart-apply').click();
  await expect(page.getByTestId('pptx-tab-chart-design')).toBeVisible();
  problems.push(...(await checkEveryTab(page)));
  await leave(page, 'pptx-tab-chart-design');

  await page.setViewportSize({ width: WIDTHS[0], height: 900 });
  await page.getByTestId('pptx-tab-insert').click();
  await page.getByTestId('pptx-insert-equation-menu').click();
  await page.getByTestId('pptx-equation-prebuilt-quadratic-formula').click();
  await expect(page.getByTestId('pptx-tab-equation')).toBeVisible();
  problems.push(...(await checkEveryTab(page)));
  await leave(page, 'pptx-tab-equation');

  await page.setViewportSize({ width: WIDTHS[0], height: 900 });
  await page.getByTestId('pptx-tab-insert').click();
  await page.getByTestId('pptx-insert-smartart').click();
  await page.getByTestId('pptx-smartart-category-process').click();
  await page.getByTestId('pptx-smartart-layout-process1').click();
  await page.getByTestId('pptx-smartart-ok').click();
  await expect(page.getByTestId('pptx-tab-smartart-design')).toBeVisible();
  problems.push(...(await checkEveryTab(page)));
  await leave(page, 'pptx-tab-smartart-design');

  await page.setViewportSize({ width: WIDTHS[0], height: 900 });
  await page.getByTestId('pptx-tab-view').click();
  await page.getByTestId('pptx-view-slide-master').click();
  await expect(page.getByTestId('pptx-tab-slide-master')).toBeVisible();
  problems.push(...(await checkEveryTab(page)));

  expect(problems).toEqual([]);
});

test('groups drop captions to icons when a tab does not fit, and get them back', async ({
  page,
}) => {
  await open(page);
  await page.setViewportSize({ width: 1800, height: 900 });
  await page.getByTestId('pptx-tab-insert').click();
  const row = page.getByTestId('pptx-ribbon-row');
  const collapsed = row.locator('[role="group"][data-collapsed="true"]');
  const table = page.getByTestId('pptx-insert-table');
  await expect(collapsed).toHaveCount(0);
  // A caption that shows gets no tooltip repeating it.
  await table.hover();
  await page.waitForTimeout(1_000);
  await expect(page.getByRole('tooltip')).toHaveCount(0);

  await page.mouse.move(0, 0);
  await page.setViewportSize({ width: 1100, height: 900 });
  // The rightmost groups collapse first.
  await expect(row.locator('[role="group"]').last()).toHaveAttribute(
    'data-collapsed',
    'true'
  );
  await expect(row.locator('[role="group"]').first()).toHaveAttribute(
    'data-collapsed',
    'false'
  );
  await page.setViewportSize({ width: 420, height: 900 });
  await expect(row.getByRole('group', { name: 'Tables' })).toHaveAttribute(
    'data-collapsed',
    'true'
  );
  // With its caption hidden the control keeps its name and gets its tooltip.
  await expect(table).toHaveAccessibleName(/Table/);
  await table.hover();
  await expect(page.getByRole('tooltip')).toContainText('Table');

  await page.mouse.move(0, 0);
  await page.setViewportSize({ width: 1800, height: 900 });
  await expect(collapsed).toHaveCount(0);
});

test('a captioned control keeps its tooltip while disabled, to say why', async ({
  page,
}) => {
  await open(page);
  await page.setViewportSize({ width: 1800, height: 900 });
  await page.getByTestId('pptx-tab-view').click();
  await page.getByTestId('pptx-view-slide-master').click();
  await expect(page.getByTestId('pptx-tab-slide-master')).toHaveAttribute(
    'aria-selected',
    'true'
  );
  // The slide master itself is selected first, which can't be deleted.
  const remove = page.getByTestId('pptx-master-delete');
  await expect(remove).toBeDisabled();
  await remove.hover({ force: true });
  await expect(page.getByRole('tooltip')).toBeVisible();
});
