import { expect, type Page, test } from '@playwright/test';

// Slide 1 of the kitchen-sink deck (ids and positions in points).
const TITLE = { shape: 2, x: 72, y: 168, w: 816, h: 116 };
const SUBTITLE = { shape: 3, x: 144, y: 306, w: 672, h: 138 };
const TITLE_TEXT = 'Q3 FY2024 Earnings Review';

function outline(page: Page) {
  return page.evaluate(() => {
    const engine = window.pptxFixture.engine();
    if (!engine) throw new Error('No presentation is open.');
    return engine.outline();
  });
}

async function shapeOn(page: Page, shapeId: number) {
  const deck = await outline(page);
  return deck.slides[0].shapes.find((s) => s.id === shapeId);
}

async function titleText(page: Page) {
  return (await shapeOn(page, TITLE.shape))?.paragraphs?.[0]?.text;
}

/** Screen position of a slide point. */
async function screen(page: Page, x: number, y: number) {
  const box = await page.getByTestId('pptx-stage').boundingBox();
  if (!box) throw new Error('The stage is not visible.');
  const deck = await outline(page);
  const scale = box.width / deck.width;
  return { x: box.x + x * scale, y: box.y + y * scale };
}

/** Starts editing the title with the caret at its end. */
async function editTitleAtEnd(page: Page) {
  const at = await screen(page, TITLE.x + TITLE.w / 2, TITLE.y + TITLE.h / 2);
  await page.mouse.dblclick(at.x, at.y);
  await expect(page.getByTestId('pptx-text-input')).toBeFocused();
  await page.keyboard.press('End');
  await expect(page.getByTestId('pptx-caret')).toBeAttached();
}

/** Still editing: the hidden text input has the keyboard and a caret shows. */
async function expectEditing(page: Page) {
  await expect(page.getByTestId('pptx-text-input')).toBeFocused();
  await expect(page.getByTestId('pptx-caret')).toBeAttached();
}

const QUERIES = {
  local: '',
  collaborative: '&collab',
  // Slide text as shared rich text (collaborative format 2).
  'collaborative shared-text': '&collab=2',
} as const;

for (const mode of [
  'local',
  'collaborative',
  'collaborative shared-text',
] as const) {
  test.describe(`${mode} engine`, () => {
    const query = QUERIES[mode];

    test.beforeEach(async ({ page }) => {
      await page.goto(
        `/?deck=generated/kitchen-sink-financial.pptx&autosave=0${query}`
      );
      await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
    });

    test('Ctrl+Z while typing undoes the text and keeps editing', async ({
      page,
    }) => {
      await editTitleAtEnd(page);
      await page.keyboard.type(' draft');
      await expect.poll(() => titleText(page)).toBe(`${TITLE_TEXT} draft`);

      await page.keyboard.press('ControlOrMeta+z');
      await expect.poll(() => titleText(page)).toBe(TITLE_TEXT);
      await expectEditing(page);
      // The caret is back where the typing started.
      await page.keyboard.type('!');
      await expect.poll(() => titleText(page)).toBe(`${TITLE_TEXT}!`);
    });

    test('typing at once after Ctrl+Z lands where the caret goes back to', async ({
      page,
    }) => {
      await editTitleAtEnd(page);
      await page.keyboard.type(' draft');
      await expect.poll(() => titleText(page)).toBe(`${TITLE_TEXT} draft`);
      await page.keyboard.press('ControlOrMeta+z');
      await page.keyboard.type('!');
      await expect.poll(() => titleText(page)).toBe(`${TITLE_TEXT}!`);
      await expectEditing(page);
    });

    test('redo puts the text back, with Ctrl+Shift+Z and Ctrl+Y', async ({
      page,
    }) => {
      await editTitleAtEnd(page);
      await page.keyboard.type(' draft');
      await expect.poll(() => titleText(page)).toBe(`${TITLE_TEXT} draft`);
      await page.keyboard.press('ControlOrMeta+z');
      await expect.poll(() => titleText(page)).toBe(TITLE_TEXT);
      await page.keyboard.press('ControlOrMeta+Shift+z');
      await expect.poll(() => titleText(page)).toBe(`${TITLE_TEXT} draft`);
      await expectEditing(page);
      await page.keyboard.press('ControlOrMeta+z');
      await expect.poll(() => titleText(page)).toBe(TITLE_TEXT);
      await page.keyboard.press('ControlOrMeta+y');
      await expect.poll(() => titleText(page)).toBe(`${TITLE_TEXT} draft`);
      await expectEditing(page);
      // The caret is after the redone text.
      await page.keyboard.type('!');
      await expect.poll(() => titleText(page)).toBe(`${TITLE_TEXT} draft!`);
    });

    test('undoes several text steps one at a time', async ({ page }) => {
      await editTitleAtEnd(page);
      await page.keyboard.type(' one');
      await expect.poll(() => titleText(page)).toBe(`${TITLE_TEXT} one`);
      // Formatting is a step of its own and ends the typing burst.
      await page.keyboard.press('ControlOrMeta+b');
      await page.keyboard.type(' two');
      await expect.poll(() => titleText(page)).toBe(`${TITLE_TEXT} one two`);

      await page.keyboard.press('ControlOrMeta+z');
      await expect.poll(() => titleText(page)).toBe(`${TITLE_TEXT} one`);
      await expectEditing(page);
      await page.keyboard.press('ControlOrMeta+z'); // the bold
      await expect.poll(() => titleText(page)).toBe(`${TITLE_TEXT} one`);
      await expectEditing(page);
      await page.keyboard.press('ControlOrMeta+z');
      await expect.poll(() => titleText(page)).toBe(TITLE_TEXT);
      await expectEditing(page);
    });

    test('undoing a change outside the text leaves editing', async ({
      page,
    }) => {
      // Move the subtitle, then edit the title.
      const from = await screen(
        page,
        SUBTITLE.x + SUBTITLE.w / 2,
        SUBTITLE.y + SUBTITLE.h / 2
      );
      await page.mouse.move(from.x, from.y);
      await page.mouse.down();
      await page.mouse.move(from.x + 40, from.y, { steps: 6 });
      await page.mouse.up();
      await expect
        .poll(async () => (await shapeOn(page, SUBTITLE.shape))?.x)
        .toBeGreaterThan(SUBTITLE.x + 5);
      await editTitleAtEnd(page);
      await page.keyboard.type(' draft');
      await expect.poll(() => titleText(page)).toBe(`${TITLE_TEXT} draft`);

      await page.keyboard.press('ControlOrMeta+z');
      await expect.poll(() => titleText(page)).toBe(TITLE_TEXT);
      await expectEditing(page);
      await page.keyboard.press('ControlOrMeta+z');
      await expect
        .poll(async () => (await shapeOn(page, SUBTITLE.shape))?.x)
        .toBeCloseTo(SUBTITLE.x, 0);
      await expect(page.getByTestId('pptx-caret')).toHaveCount(0);
    });
  });
}
