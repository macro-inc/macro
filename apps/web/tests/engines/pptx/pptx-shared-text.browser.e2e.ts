import { expect, type Page, test } from '@playwright/test';

// Slide 1 of the kitchen-sink deck: the title placeholder (points).
const TITLE = { shape: 2, x: 72, y: 168, w: 816, h: 116 };

async function screen(page: Page, x: number, y: number) {
  const box = await page.getByTestId('pptx-stage').boundingBox();
  if (!box) throw new Error('The stage is not visible.');
  const width = await page.evaluate(
    async () => (await window.pptxFixture.engine()?.outline())?.width ?? 0
  );
  const scale = box.width / width;
  return { x: box.x + x * scale, y: box.y + y * scale };
}

/** The title's text as the engine has it. */
function titleText(page: Page) {
  return page.evaluate(async (shape) => {
    const deck = await window.pptxFixture.engine()?.outline();
    return deck?.slides[0].shapes
      .find((s) => s.id === shape)
      ?.paragraphs?.map((p) => p.text)
      .join('\n');
  }, TITLE.shape);
}

/** The title's shared text key and plain text (without its paragraph end). */
async function sharedTitle(page: Page) {
  const texts = await page.evaluate(
    () => window.pptxFixture.sharedTexts?.() ?? {}
  );
  const entry = Object.entries(texts).find(
    ([key]) =>
      key.startsWith('/ppt/slides/slide1.xml|') &&
      key.endsWith(`|${TITLE.shape}`)
  );
  if (!entry) throw new Error('The title has no shared text.');
  return { key: entry[0], text: entry[1].replace(/\n$/, '') };
}

test.beforeEach(async ({ page }) => {
  await page.goto(
    '/?deck=generated/kitchen-sink-financial.pptx&autosave=0&collab=2'
  );
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
});

test('slide text is shared as rich text, and typing writes to it', async ({
  page,
}) => {
  const { text } = await sharedTitle(page);
  expect(text).toBe(await titleText(page));
  const middle = await screen(
    page,
    TITLE.x + TITLE.w / 2,
    TITLE.y + TITLE.h / 2
  );
  await page.mouse.dblclick(middle.x, middle.y);
  await expect(page.getByTestId('pptx-text-input')).toBeFocused();
  await page.keyboard.press('End');
  await page.keyboard.type(' typed');
  await expect
    .poll(async () => (await sharedTitle(page)).text)
    .toBe(`${text} typed`);
  expect(await titleText(page)).toBe(`${text} typed`);
});

test('another person typing in the same text box keeps both people’s text', async ({
  page,
}) => {
  const { key, text } = await sharedTitle(page);
  const middle = await screen(
    page,
    TITLE.x + TITLE.w / 2,
    TITLE.y + TITLE.h / 2
  );
  await page.mouse.dblclick(middle.x, middle.y);
  await expect(page.getByTestId('pptx-text-input')).toBeFocused();
  await page.keyboard.press('Home');
  // Their text arrives at the end while this person types at the start,
  // some of it while edits are on their way to the engine. (After the
  // caret, so it doesn't move it: the caret keeps its offset across other
  // people's edits, as with whole shapes; following them is later work.)
  await page.evaluate(
    (k) => window.pptxFixture.remoteInsert?.(k, 'end', ' (draft)'),
    key
  );
  await Promise.all([
    page.keyboard.type('Now: ', { delay: 15 }),
    page.evaluate(
      (k) => window.pptxFixture.remoteInsert?.(k, 'end', ' v2'),
      key
    ),
  ]);
  const expected = `Now: ${text} (draft) v2`;
  await expect.poll(async () => (await sharedTitle(page)).text).toBe(expected);
  await expect.poll(() => titleText(page)).toBe(expected);
  await page.keyboard.type('!');
  await expect.poll(() => titleText(page)).toBe(`Now: !${text} (draft) v2`);
  expect((await sharedTitle(page)).text).toBe(`Now: !${text} (draft) v2`);
});
