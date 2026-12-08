import { expect, type Page, test } from '@playwright/test';

// Keys pressed while editing is still starting (its text loads in the
// worker) land in the text, in order, as they would a moment later.

const TITLE = { shape: 2, x: 72, y: 168, w: 816, h: 116 };
const TITLE_TEXT = 'Q3 FY2024 Earnings Review';

async function open(page: Page) {
  await page.goto('/?deck=generated/kitchen-sink-financial.pptx&autosave=0');
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
}

function outline(page: Page) {
  return page.evaluate(() => {
    const engine = window.pptxFixture.engine();
    if (!engine) throw new Error('No presentation is open.');
    return engine.outline();
  });
}

async function screen(page: Page, x: number, y: number) {
  const box = await page.getByTestId('pptx-stage').boundingBox();
  if (!box) throw new Error('The stage is not visible.');
  const deck = await outline(page);
  const scale = box.width / deck.width;
  return { x: box.x + x * scale, y: box.y + y * scale };
}

async function titleText(page: Page) {
  const deck = await outline(page);
  return deck.slides[0].shapes
    .find((s) => s.id === TITLE.shape)
    ?.paragraphs?.map((p) => p.text)
    .join('\n');
}

test('End and typing right after a double-click go into the text', async ({
  page,
}) => {
  await open(page);
  const at = await screen(page, TITLE.x + 120, TITLE.y + TITLE.h / 2);
  await page.mouse.dblclick(at.x, at.y);
  await page.keyboard.press('End');
  await page.keyboard.type(' X');
  await expect.poll(() => titleText(page)).toBe(`${TITLE_TEXT} X`);
  await expect(page.getByTestId('pptx-text-input')).toBeFocused();
});

test('typing fast on a selected shape replaces its text with every key', async ({
  page,
}) => {
  await open(page);
  const at = await screen(page, TITLE.x + 120, TITLE.y + TITLE.h / 2);
  await page.mouse.click(at.x, at.y);
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
  await page.keyboard.type('New title');
  await expect.poll(() => titleText(page)).toBe('New title');
});

test('typing right after inserting a text box goes into the new box', async ({
  page,
}) => {
  await open(page);
  const before = (await outline(page)).slides[0].shapes.length;
  await page.getByTestId('pptx-tab-insert').click();
  // Dispatched: the narrow ribbon can draw another button over this one.
  await page.getByTestId('pptx-insert-textbox').dispatchEvent('click');
  // Text box arms a placement tool; a click on an empty part of the slide
  // places the box, and the keys typed at once go into it.
  const empty = await screen(page, 100, 470);
  await page.mouse.click(empty.x, empty.y);
  await page.keyboard.type('Fresh note');
  await expect
    .poll(async () => {
      const shapes = (await outline(page)).slides[0].shapes;
      return shapes.length === before + 1
        ? shapes.at(-1)?.paragraphs?.[0]?.text
        : undefined;
    })
    .toBe('Fresh note');
});

test('Tab right after clicking a table cell moves to the next cell', async ({
  page,
}) => {
  await open(page);
  await page.getByTestId('pptx-thumbnail').nth(5).click();
  const table = (await outline(page)).slides[5].shapes.find(
    (s) => s.kind === 'table'
  );
  if (!table?.table) throw new Error('No table on slide 6.');
  const xs = [table.x];
  for (const w of table.table.columnWidths) xs.push(xs[xs.length - 1] + w);
  const ys = [table.y];
  for (const h of table.table.laidOutRowHeights) ys.push(ys[ys.length - 1] + h);
  const cell = await screen(page, (xs[1] + xs[2]) / 2, (ys[1] + ys[2]) / 2);
  await page.mouse.click(cell.x, cell.y);
  await page.keyboard.press('Tab');
  await page.keyboard.type('Z');
  await expect
    .poll(
      async () =>
        (await outline(page)).slides[5].shapes.find((s) => s.id === table.id)
          ?.table?.rows[1][2]
    )
    .toBe('Z');
  await expect(page.getByTestId('pptx-text-input')).toBeFocused();
});

test('a misspelling underline never stays where its word was', async ({
  page,
}) => {
  await open(page);
  const at = await screen(page, TITLE.x + 120, TITLE.y + TITLE.h / 2);
  await page.mouse.dblclick(at.x, at.y);
  await page.keyboard.press('End');
  await page.keyboard.type(' Teh ');
  const teh = page.locator('[data-testid="pptx-squiggle"][data-word="Teh"]');
  await expect(teh).toHaveCount(1);
  const before = await teh.boundingBox();
  if (!before) throw new Error('No underline.');
  // Text typed before the word moves it: as soon as the text changes, the
  // underline is gone or has moved with the word.
  await page.keyboard.press('Home');
  await page.keyboard.type('Wide ');
  await expect.poll(() => titleText(page)).toBe(`Wide ${TITLE_TEXT} Teh `);
  const stale = await page
    .locator('[data-testid="pptx-squiggle"][data-word="Teh"]')
    .evaluateAll(
      (nodes, x) =>
        nodes.filter((n) => Math.abs(n.getBoundingClientRect().x - x) < 1)
          .length,
      before.x
    );
  expect(stale).toBe(0);
  // And it comes back under the word once the check runs again.
  await expect(teh).toHaveCount(1);
});

test('Escape and Ctrl+Z typed right after the text apply after it, in order', async ({
  page,
}) => {
  await open(page);
  const at = await screen(page, TITLE.x + 120, TITLE.y + TITLE.h / 2);
  await page.mouse.dblclick(at.x, at.y);
  await page.keyboard.press('End');
  await page.keyboard.type(' draft');
  await page.keyboard.press('ControlOrMeta+z');
  await page.keyboard.type('!');
  await page.keyboard.press('Escape');
  // The typing was undone in place, "!" went where it had started, and
  // Escape then ended editing with the box selected.
  await expect.poll(() => titleText(page)).toBe(`${TITLE_TEXT}!`);
  await expect(page.getByTestId('pptx-caret')).toHaveCount(0);
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
});
