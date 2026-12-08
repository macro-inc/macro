import { expect, type Page, test } from '@playwright/test';

// Slide 1 of the kitchen-sink deck: the title placeholder (points).
const TITLE = { shape: 2, x: 72, y: 168, w: 816, h: 116 };
const LINES = ['Alpha beta gamma', 'Delta epsilon', 'Zeta eta'];

async function open(page: Page) {
  await page.goto('/?deck=generated/kitchen-sink-financial.pptx');
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
}

function outline(page: Page) {
  return page.evaluate(() => {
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

/** Screen position of the caret stop before character `offset` of a title paragraph. */
async function at(page: Page, paragraph: number, offset: number) {
  const layout = await page.evaluate((shape) => {
    const engine = window.pptxFixture.engine();
    if (!engine) throw new Error('No presentation is open.');
    return engine.textLayout(0, shape);
  }, TITLE.shape);
  if (!layout) throw new Error('The title has no text layout.');
  const line = layout.lines.find(
    (l) => l.paragraph === paragraph && l.stops.some((s) => s.index === offset)
  );
  const stop = line?.stops.find((s) => s.index === offset);
  if (!line || !stop) throw new Error(`No line holds ${paragraph}:${offset}.`);
  const [a, b, c, d, e, f] = layout.transform;
  const x = stop.x;
  const y = (line.top + line.bottom) / 2;
  return screen(page, a * x + c * y + e, b * x + d * y + f);
}

/** The selected text, as Copy would put it on the clipboard. */
function selected(page: Page) {
  return page.getByTestId('pptx-text-input').evaluate((input) => {
    const data = new DataTransfer();
    input.dispatchEvent(
      new ClipboardEvent('copy', {
        clipboardData: data,
        bubbles: true,
        cancelable: true,
      })
    );
    return data.getData('text/plain');
  });
}

async function titleText(page: Page) {
  const deck = await outline(page);
  return deck.slides[0].shapes
    .find((s) => s.id === TITLE.shape)
    ?.paragraphs?.map((p) => p.text);
}

/** Puts three paragraphs in the title and leaves it in text editing. */
async function editThreeParagraphs(page: Page) {
  await open(page);
  const middle = await screen(
    page,
    TITLE.x + TITLE.w / 2,
    TITLE.y + TITLE.h / 2
  );
  await page.mouse.dblclick(middle.x, middle.y);
  await expect(page.getByTestId('pptx-text-selection').first()).toBeAttached();
  await page.keyboard.press('ControlOrMeta+a');
  await page.keyboard.type(LINES.join('\n'));
  await expect.poll(() => titleText(page)).toEqual(LINES);
  // Presses farther apart than a double-click, so none joins the last one.
  await page.waitForTimeout(600);
}

/** Two presses at one spot, as a person double-clicks. */
async function doubleClick(page: Page, p: { x: number; y: number }) {
  await page.mouse.click(p.x, p.y, { clickCount: 2 });
}

test('a double-click on text that is not being edited selects the word', async ({
  page,
}) => {
  await open(page);
  // "Earnings" in "Q3 FY2024 Earnings Review".
  const word = await at(page, 0, 12);
  await doubleClick(page, word);
  await expect.poll(() => selected(page)).toBe('Earnings');
});

test('a fast triple-click on text that is not being edited selects the paragraph', async ({
  page,
}) => {
  await open(page);
  // The third press lands while editing is still loading the text's layout.
  const word = await at(page, 0, 12);
  await page.mouse.click(word.x, word.y, { clickCount: 3 });
  await expect.poll(() => selected(page)).toBe('Q3 FY2024 Earnings Review');
});

/** Holds every text layout the engine returns for `ms`, as a slow worker would. */
function slowLayouts(page: Page, ms: number) {
  return page.evaluate((delay) => {
    const engine = window.pptxFixture.engine();
    if (!engine) throw new Error('No presentation is open.');
    const real = engine.textLayout.bind(engine);
    engine.textLayout = async (...args: Parameters<typeof real>) => {
      await new Promise((resolve) => setTimeout(resolve, delay));
      return real(...args);
    };
  }, ms);
}

test('dragging on the second press of a double-click selects by words', async ({
  page,
}) => {
  await open(page);
  // From "FY2024" to "Review" in "Q3 FY2024 Earnings Review".
  const from = await at(page, 0, 5);
  const to = await at(page, 0, 21);
  const titleX = async () =>
    (await outline(page)).slides[0].shapes.find((s) => s.id === TITLE.shape)?.x;
  const before = await titleX();
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.up();
  await page.mouse.down({ clickCount: 2 });
  await page.mouse.move(to.x, to.y, { steps: 5 });
  await page.mouse.up({ clickCount: 2 });
  await expect.poll(() => selected(page)).toBe('FY2024 Earnings Review');
  // The title stayed where it was.
  expect(await titleX()).toBe(before);
});

test('a Shift-click while the text loads extends what the double-click selected', async ({
  page,
}) => {
  await open(page);
  // "Earnings" in "Q3 FY2024 Earnings Review", then just before "iew".
  const word = await at(page, 0, 12);
  const later = await at(page, 0, 22);
  await slowLayouts(page, 500);
  await doubleClick(page, word);
  await page.keyboard.down('Shift');
  await page.mouse.click(later.x, later.y);
  await page.keyboard.up('Shift');
  await expect.poll(() => selected(page)).toBe('Earnings Rev');
});

test('selects a word by double-click and a paragraph by triple-click', async ({
  page,
}) => {
  await editThreeParagraphs(page);
  await doubleClick(page, await at(page, 1, 8));
  await expect.poll(() => selected(page)).toBe('epsilon');
  await page.waitForTimeout(600);
  const beta = await at(page, 0, 7);
  await page.mouse.click(beta.x, beta.y, { clickCount: 3 });
  await expect.poll(() => selected(page)).toBe('Alpha beta gamma');
});

test('a drag selects across lines and paragraphs, and typing replaces it', async ({
  page,
}) => {
  await editThreeParagraphs(page);
  const from = await at(page, 0, 7); // before the "e" of "beta"
  const to = await at(page, 2, 2); // before the "t" of "Zeta"
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(to.x, to.y, { steps: 12 });
  await page.mouse.up();
  await expect.poll(() => selected(page)).toBe('eta gamma\nDelta epsilon\nZe');
  await expect(page.getByTestId('pptx-text-selection')).toHaveCount(3);
  await page.keyboard.type('X');
  await expect.poll(() => titleText(page)).toEqual(['Alpha bXta eta']);
});

test('a drag after a double-click grows by whole words', async ({ page }) => {
  await editThreeParagraphs(page);
  const gamma = await at(page, 0, 12);
  await page.mouse.click(gamma.x, gamma.y);
  await page.mouse.down({ clickCount: 2 });
  const alpha = await at(page, 0, 2);
  await page.mouse.move(alpha.x, alpha.y, { steps: 8 });
  await page.mouse.up({ clickCount: 2 });
  await expect.poll(() => selected(page)).toBe('Alpha beta gamma');
});

test('shift extends the selection by click and by arrow keys', async ({
  page,
}) => {
  await editThreeParagraphs(page);
  const start = await at(page, 0, 6); // before "beta"
  await page.mouse.click(start.x, start.y);
  await page.waitForTimeout(600);
  const end = await at(page, 1, 4); // before the "a" of "Delta"
  await page.keyboard.down('Shift');
  await page.mouse.click(end.x, end.y);
  await page.keyboard.up('Shift');
  await expect.poll(() => selected(page)).toBe('beta gamma\nDelt');
  await page.keyboard.press('Shift+ArrowRight');
  await expect.poll(() => selected(page)).toBe('beta gamma\nDelta');
  await page.keyboard.press('Shift+ArrowLeft');
  await page.keyboard.press('Shift+ArrowLeft');
  await expect.poll(() => selected(page)).toBe('beta gamma\nDel');
});

test('Ctrl+A selects all the text, and Backspace deletes a selection', async ({
  page,
}) => {
  await editThreeParagraphs(page);
  const eta = await at(page, 2, 6);
  await doubleClick(page, eta);
  await expect.poll(() => selected(page)).toBe('eta');
  await page.keyboard.press('Backspace');
  await expect
    .poll(() => titleText(page))
    .toEqual(['Alpha beta gamma', 'Delta epsilon', 'Zeta ']);
  await page.keyboard.press('ControlOrMeta+a');
  await expect
    .poll(() => selected(page))
    .toBe('Alpha beta gamma\nDelta epsilon\nZeta ');
});
