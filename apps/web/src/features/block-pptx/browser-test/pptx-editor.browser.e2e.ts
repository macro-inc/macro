import { expect, type Page, test } from '@playwright/test';

const KITCHEN_SINK = 'generated/kitchen-sink-financial.pptx';
// Slide 1 of the kitchen-sink deck (ids and positions in points).
const TITLE = { slide: 256, shape: 2, x: 72, y: 168, w: 816, h: 116 };
const SUBTITLE = { slide: 256, shape: 3, x: 144, y: 306, w: 672, h: 138 };

async function open(page: Page, deck = KITCHEN_SINK, query = '') {
  await page.goto(`/?deck=${encodeURIComponent(deck)}${query}`);
  await expect(page.getByTestId('pptx-editor')).toBeVisible();
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
  await expect.poll(() => inkedFraction(page)).toBeGreaterThan(0.01);
}

/** Share of slide-canvas pixels that differ from its corner (0 = blank). */
function inkedFraction(page: Page): Promise<number> {
  return page.getByTestId('pptx-slide-canvas').evaluate((node) => {
    const canvas = node as HTMLCanvasElement;
    const ctx = canvas.getContext('2d');
    if (!ctx || canvas.width < 2) return 0;
    const { data } = ctx.getImageData(0, 0, canvas.width, canvas.height);
    const [r, g, b] = [data[0], data[1], data[2]];
    let inked = 0;
    for (let i = 0; i < data.length; i += 4) {
      const d =
        Math.abs(data[i] - r) +
        Math.abs(data[i + 1] - g) +
        Math.abs(data[i + 2] - b);
      if (d > 40) inked++;
    }
    return inked / (data.length / 4);
  });
}

function outline(page: Page) {
  return page.evaluate(async () => {
    const engine = window.pptxFixture.engine();
    if (!engine) throw new Error('No presentation is open.');
    return engine.outline();
  });
}

async function shapeOn(page: Page, slideIndex: number, shapeId: number) {
  const deck = await outline(page);
  return deck.slides[slideIndex].shapes.find((s) => s.id === shapeId);
}

/** Screen position of a slide point. */
async function screen(page: Page, x: number, y: number) {
  const box = await page.getByTestId('pptx-stage').boundingBox();
  if (!box) throw new Error('The stage is not visible.');
  const deck = await outline(page);
  const scale = box.width / deck.width;
  return { x: box.x + x * scale, y: box.y + y * scale };
}

async function center(page: Page, s: typeof TITLE) {
  return screen(page, s.x + s.w / 2, s.y + s.h / 2);
}

test('renders the deck, its thumbnails, and native charts', async ({
  page,
}) => {
  await open(page);
  await expect(page.getByTestId('pptx-thumbnail')).toHaveCount(8);
  await expect(page.getByTestId('pptx-thumbnail').first()).toHaveAttribute(
    'aria-label',
    'Slide 1: Q3 FY2024 Earnings Review'
  );
  // Slide 4 holds a combo chart drawn by the engine, not a fallback image.
  await page.getByTestId('pptx-thumbnail').nth(3).click();
  await expect(page.getByTestId('pptx-thumbnail').nth(3)).toHaveAttribute(
    'aria-current',
    /true|page/
  );
  await expect.poll(() => inkedFraction(page)).toBeGreaterThan(0.05);
});

test('types into a placeholder, undoes, and autosaves', async ({ page }) => {
  await open(page);
  const at = await center(page, TITLE);
  await page.mouse.dblclick(at.x, at.y);
  // A double-click starts editing with the word under it selected.
  await expect(page.getByTestId('pptx-text-selection')).toBeAttached();
  await page.keyboard.press('End');
  await page.keyboard.type(' (draft)');
  await expect
    .poll(
      async () => (await shapeOn(page, 0, TITLE.shape))?.paragraphs?.[0]?.text
    )
    .toBe('Q3 FY2024 Earnings Review (draft)');
  await expect
    .poll(() => page.evaluate(() => window.pptxFixture.saves()))
    .toBeGreaterThan(0);
  // Saving is silent: no Saving… or Saved status shows.
  await expect(page.getByTestId('pptx-save-state')).toHaveCount(0);
  const saved = await page.evaluate(() =>
    Array.from(window.pptxFixture.saved()?.slice(0, 2) ?? [])
  );
  expect(saved).toEqual([0x50, 0x4b]); // A zip ("PK").

  await page.keyboard.press('Escape');
  await page.keyboard.press('ControlOrMeta+z');
  await expect
    .poll(
      async () => (await shapeOn(page, 0, TITLE.shape))?.paragraphs?.[0]?.text
    )
    .toBe('Q3 FY2024 Earnings Review');
});

test('moves a shape by dragging and resizes it with a handle', async ({
  page,
}) => {
  await open(page);
  const from = await center(page, SUBTITLE);
  await page.mouse.click(from.x, from.y);
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
  // A press right after the click would be a double-click's second press,
  // which starts editing the text (a drag from it selects words).
  await page.waitForTimeout(600);
  const to = await screen(
    page,
    SUBTITLE.x + SUBTITLE.w / 2 + 48,
    SUBTITLE.y + SUBTITLE.h / 2 + 24
  );
  // Alt drops it exactly where it is let go, wherever a guide sits nearby.
  const before = await page.getByTestId('pptx-selection').boundingBox();
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.keyboard.down('Alt');
  await page.mouse.move(to.x, to.y, { steps: 8 });
  // The selection moves with the shape while it is dragged, not after.
  await expect
    .poll(
      async () =>
        ((await page.getByTestId('pptx-selection').boundingBox())?.x ?? 0) -
        (before?.x ?? 0)
    )
    .toBeCloseTo(to.x - from.x, -0.5);
  await page.mouse.up();
  await page.keyboard.up('Alt');
  await expect
    .poll(async () => (await shapeOn(page, 0, SUBTITLE.shape))?.x)
    .toBeCloseTo(SUBTITLE.x + 48, 0);
  const moved = await shapeOn(page, 0, SUBTITLE.shape);
  expect(moved?.y).toBeCloseTo(SUBTITLE.y + 24, 0);

  const handle = page.getByTestId('pptx-handle-se');
  const box = await handle.boundingBox();
  if (!box) throw new Error('The resize handle is not visible.');
  const grip = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
  const scale = (to.x - from.x) / 48;
  await page.mouse.move(grip.x, grip.y);
  await page.mouse.down();
  await page.mouse.move(grip.x + 40 * scale, grip.y + 20 * scale, {
    steps: 6,
  });
  await page.mouse.up();
  await expect
    .poll(async () => (await shapeOn(page, 0, SUBTITLE.shape))?.w)
    .toBeCloseTo(SUBTITLE.w + 40, 0);
});

test('turns several selected shapes together with the rotation handle', async ({
  page,
}) => {
  await open(page);
  const title = await center(page, TITLE);
  const subtitle = await center(page, SUBTITLE);
  await page.mouse.click(title.x, title.y);
  await page.keyboard.down('Shift');
  await page.mouse.click(subtitle.x, subtitle.y);
  await page.keyboard.up('Shift');
  await expect(page.getByTestId('pptx-selection-outline')).toHaveCount(2);
  const handle = await page.getByTestId('pptx-rotate-handle').boundingBox();
  if (!handle) throw new Error('No rotation handle on the selection.');
  // The two shapes' bounds center on (480, 306); due right is a quarter turn.
  const right = await screen(page, 480 + 300, 306);
  await page.mouse.move(
    handle.x + handle.width / 2,
    handle.y + handle.height / 2
  );
  await page.mouse.down();
  await page.mouse.move(right.x, right.y, { steps: 8 });
  await page.mouse.up();
  const turned = async (id: number) => {
    const s = await shapeOn(page, 0, id);
    return (
      s && {
        rotation: s.rotation,
        cx: Math.round(s.x + s.w / 2),
        cy: Math.round(s.y + s.h / 2),
      }
    );
  };
  // Each turns a quarter and its center swings about the group's center.
  await expect
    .poll(() => turned(TITLE.shape))
    .toEqual({
      rotation: 90,
      cx: 560,
      cy: 306,
    });
  expect(await turned(SUBTITLE.shape)).toEqual({
    rotation: 90,
    cx: 411,
    cy: 306,
  });
});

test('inserts a text box and types into it', async ({ page }) => {
  await open(page);
  const before = (await outline(page)).slides[0]?.shapes.length ?? 0;
  await page.getByTestId('pptx-tab-insert').click();
  await page.getByTestId('pptx-insert-textbox').click();
  // The tool is armed: a click on the slide places the box.
  const stageBox = await page.getByTestId('pptx-stage').boundingBox();
  if (!stageBox) throw new Error('The stage is not visible.');
  await page.mouse.click(
    stageBox.x + stageBox.width * 0.1,
    stageBox.y + stageBox.height * 0.86
  );
  // The caret is a zero-width line, which Playwright never calls visible.
  await expect(page.getByTestId('pptx-caret')).toBeAttached();
  await page.keyboard.type('Inserted note');
  await expect
    .poll(async () => {
      const shapes = (await outline(page)).slides[0]?.shapes ?? [];
      return shapes.length === before + 1
        ? shapes.at(-1)?.paragraphs?.[0]?.text
        : undefined;
    })
    .toBe('Inserted note');
});

test('Text box arms a tool: a drag sets the width, Escape disarms', async ({
  page,
}) => {
  await open(page);
  const count = async () => (await outline(page)).slides[0]?.shapes.length;
  const before = await count();
  await page.getByTestId('pptx-tab-insert').click();
  const button = page.getByTestId('pptx-insert-textbox');
  await button.click();
  await expect(button).toHaveAttribute('aria-pressed', 'true');
  // Escape disarms without placing anything.
  await page.keyboard.press('Escape');
  await expect(button).toHaveAttribute('aria-pressed', 'false');
  const empty = await screen(page, 100, 470);
  await page.mouse.click(empty.x, empty.y);
  expect(await count()).toBe(before);

  // A drag from (100, 470) to (400, 480) places a box 300pt wide there.
  await button.click();
  const from = await screen(page, 100, 470);
  const to = await screen(page, 400, 480);
  await page.mouse.move(from.x, from.y);
  await page.mouse.down();
  await page.mouse.move(to.x, to.y, { steps: 6 });
  await expect(page.getByTestId('pptx-marquee')).toBeVisible();
  await page.mouse.up();
  await expect(page.getByTestId('pptx-caret')).toBeAttached();
  await expect(button).toHaveAttribute('aria-pressed', 'false');
  await page.keyboard.type('Dragged');
  await expect
    .poll(async () => {
      const s = (await outline(page)).slides[0].shapes.at(-1);
      return (
        s && {
          x: Math.round(s.x),
          y: Math.round(s.y),
          w: Math.round(s.w),
          text: s.paragraphs?.[0]?.text,
        }
      );
    })
    .toEqual({ x: 100, y: 470, w: 300, text: 'Dragged' });
});

test('adds and deletes slides from the rail', async ({ page }) => {
  await open(page);
  await page
    .getByTestId('pptx-slide-rail')
    .getByRole('button', { name: 'New slide' })
    .click();
  await expect(page.getByTestId('pptx-thumbnail')).toHaveCount(9);
  const thumbnail = page.getByTestId('pptx-thumbnail').nth(1);
  await thumbnail.hover();
  await thumbnail
    .locator('..')
    .getByRole('button', { name: 'Delete slide' })
    .click();
  await expect(page.getByTestId('pptx-thumbnail')).toHaveCount(8);
});

test('loads an edit saved elsewhere, as an AI tool call would', async ({
  page,
}) => {
  await open(page);
  const result = await page.evaluate(
    ({ title }) =>
      window.pptxFixture.externalEdit([
        {
          op: 'setText',
          slide: title.slide,
          shape: title.shape,
          text: 'Q3 FY2024 Earnings Review — Board Draft',
        },
        {
          op: 'addSlide',
          layout: 'Title Only',
          after: title.slide,
          title: 'Key risks',
        },
      ]),
    { title: TITLE }
  );
  expect(result.structureChanged).toBe(true);
  await expect(page.getByTestId('fixture-notice')).toHaveText(
    'Updated with changes made elsewhere.'
  );
  await expect(page.getByTestId('pptx-thumbnail')).toHaveCount(9);
  await expect(page.getByTestId('pptx-thumbnail').first()).toHaveAttribute(
    'aria-label',
    'Slide 1: Q3 FY2024 Earnings Review — Board Draft'
  );
  await expect(page.getByTestId('pptx-thumbnail').nth(1)).toHaveAttribute(
    'aria-label',
    'Slide 2: Key risks'
  );
});

test('keeps unsaved edits when the stored file changes elsewhere', async ({
  page,
}) => {
  await open(page, KITCHEN_SINK, '&autosave=0');
  const at = await center(page, TITLE);
  await page.mouse.dblclick(at.x, at.y);
  // A double-click starts editing with the word under it selected.
  await expect(page.getByTestId('pptx-text-selection')).toBeAttached();
  await page.keyboard.press('End');
  await page.keyboard.type('!');
  // Unsaved changes show no status either.
  await expect(page.getByTestId('pptx-save-state')).toHaveCount(0);
  await page.evaluate(
    ({ subtitle }) =>
      window.pptxFixture.externalEdit([
        {
          op: 'setText',
          slide: subtitle.slide,
          shape: subtitle.shape,
          text: 'Changed elsewhere',
        },
      ]),
    { subtitle: SUBTITLE }
  );
  await expect(page.getByTestId('fixture-notice')).toContainText(
    'changed elsewhere'
  );
  const title = await shapeOn(page, 0, TITLE.shape);
  expect(title?.paragraphs?.[0]?.text).toBe('Q3 FY2024 Earnings Review!');
});

test('a deck changed elsewhere unannounced is never saved over', async ({
  page,
}) => {
  await open(page, KITCHEN_SINK, '&autosave=0');
  const at = await center(page, TITLE);
  await page.mouse.dblclick(at.x, at.y);
  // A double-click starts editing with the word under it selected.
  await expect(page.getByTestId('pptx-text-selection')).toBeAttached();
  await page.keyboard.press('End');
  await page.keyboard.type('!');
  const state = page.getByTestId('pptx-save-state');
  await expect(state).toHaveCount(0);
  // An agent stores a new version, and the editor is not told.
  await page.evaluate(
    ({ subtitle }) =>
      window.pptxFixture.externalEdit(
        [
          {
            op: 'setText',
            slide: subtitle.slide,
            shape: subtitle.shape,
            text: 'Changed elsewhere',
          },
        ],
        { announce: false }
      ),
    { subtitle: SUBTITLE }
  );

  // The save is refused and says why; the edit stays on screen, unsaved.
  await page.keyboard.press('ControlOrMeta+s');
  await expect(state).toHaveText('Save failed');
  await expect
    .poll(() => page.evaluate(() => window.pptxFixture.errors()))
    .toContainEqual(expect.stringContaining('changed elsewhere'));
  expect(await page.evaluate(() => window.pptxFixture.saves())).toBe(0);
  const title = await shapeOn(page, 0, TITLE.shape);
  expect(title?.paragraphs?.[0]?.text).toBe('Q3 FY2024 Earnings Review!');

  // The stored version is the agent's, untouched.
  const stored = await page.evaluate(() => window.pptxFixture.storedOutline());
  const storedShape = (id: number) =>
    stored.slides[0].shapes.find((s) => s.id === id)?.paragraphs?.[0]?.text;
  expect(storedShape(SUBTITLE.shape)).toBe('Changed elsewhere');
  expect(storedShape(TITLE.shape)).toBe('Q3 FY2024 Earnings Review');

  // Saving again doesn't overwrite it either.
  await state.click();
  await expect
    .poll(() => page.evaluate(() => window.pptxFixture.errors().length))
    .toBe(2);
  expect(await page.evaluate(() => window.pptxFixture.saves())).toBe(0);
});

test('opens real-world decks', async ({ page }) => {
  for (const deck of [
    'wild/dallasfed-fiscal-policy.pptx',
    'wild/milwaukee-2017-proposed-budget-overview.pptx',
    'generated/charts-advanced.pptx',
  ]) {
    await open(page, deck);
    expect((await outline(page)).slides.length).toBeGreaterThan(1);
  }
});

test('read-only viewers cannot edit', async ({ page }) => {
  await open(page, KITCHEN_SINK, '&readonly');
  const at = await center(page, TITLE);
  await page.mouse.dblclick(at.x, at.y);
  await page.keyboard.type('nope');
  await expect(page.getByTestId('pptx-caret')).toHaveCount(0);
  const title = await shapeOn(page, 0, TITLE.shape);
  expect(title?.paragraphs?.[0]?.text).toBe('Q3 FY2024 Earnings Review');
  expect(await page.evaluate(() => window.pptxFixture.saves())).toBe(0);
});

test('editing a shape low in the stack keeps the shapes above it on top', async ({
  page,
}) => {
  await open(page);
  // A full-slide magenta box with text, sent behind every other shape.
  await page.evaluate(
    ({ slide }) =>
      window.pptxFixture.externalEdit([
        {
          op: 'addShape',
          slide,
          shape: { kind: 'shape', preset: 'rect', text: 'Backdrop' },
          x: 0,
          y: 0,
          w: 960,
          h: 540,
        },
      ]),
    { slide: TITLE.slide }
  );
  await expect
    .poll(async () => (await outline(page)).slides[0].shapes.length)
    .toBe(8);
  const added = (await outline(page)).slides[0].shapes.at(-1);
  if (!added) throw new Error('The box was not added.');
  await page.evaluate(
    ({ slide, shape }) =>
      window.pptxFixture.externalEdit([
        {
          op: 'setFill',
          slide,
          shape,
          fill: { kind: 'solid', color: 'FF00FF' },
        },
        { op: 'reorderShape', slide, shape, to: 'back' },
      ]),
    { slide: TITLE.slide, shape: added.id }
  );
  await expect
    .poll(async () => (await outline(page)).slides[0].shapes[0].id)
    .toBe(added.id);

  /** The canvas pixel at a slide point. */
  const pixel = (x: number, y: number) =>
    page.getByTestId('pptx-slide-canvas').evaluate(
      (node, at) => {
        const canvas = node as HTMLCanvasElement;
        const scale = canvas.width / 960;
        const ctx = canvas.getContext('2d');
        const data = ctx?.getImageData(
          Math.round(at.x * scale),
          Math.round(at.y * scale),
          1,
          1
        ).data;
        return data ? [data[0], data[1], data[2]] : [];
      },
      { x, y }
    );
  const magenta = (rgb: number[]) =>
    rgb[0] > 200 && rgb[1] < 60 && rgb[2] > 200;
  // The accent band along the top sits above the box.
  await expect.poll(async () => magenta(await pixel(480, 12))).toBe(false);

  // Type into the box: the band still covers it while it is edited.
  const at = await screen(page, 40, 470);
  await page.mouse.dblclick(at.x, at.y);
  await expect(page.getByTestId('pptx-text-input')).toBeFocused();
  await page.keyboard.type('!');
  await expect(page.getByTestId('pptx-caret')).toBeAttached();
  // Drawn from the editing layers: under the box, the box, what is above.
  await expect(page.getByTestId('pptx-slide-canvas')).toHaveAttribute(
    'data-layers',
    '3'
  );
  expect(magenta(await pixel(480, 12))).toBe(false);
  expect(magenta(await pixel(40, 470))).toBe(true);
});
