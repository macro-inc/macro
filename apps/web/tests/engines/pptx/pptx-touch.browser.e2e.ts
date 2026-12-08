import {
  type BrowserContext,
  type CDPSession,
  expect,
  type Page,
  test,
} from '@playwright/test';

const KITCHEN_SINK = 'generated/kitchen-sink-financial.pptx';

type Point = { x: number; y: number };

/** An iPad in portrait, driven by real touch events. */
async function tablet(context: BrowserContext) {
  const page = await context.newPage();
  await page.setViewportSize({ width: 820, height: 1180 });
  const cdp = await context.newCDPSession(page);
  await page.goto(`/?deck=${encodeURIComponent(KITCHEN_SINK)}&autosave=0`);
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
  return { page, cdp };
}

test.use({ isMobile: true, hasTouch: true });

function outline(page: Page) {
  return page.evaluate(async () => window.pptxFixture.engine()!.outline());
}

/** Screen position of a slide point. */
async function screen(page: Page, x: number, y: number): Promise<Point> {
  const box = (await page.getByTestId('pptx-stage').boundingBox())!;
  const deck = await outline(page);
  const scale = box.width / deck.width;
  return { x: box.x + x * scale, y: box.y + y * scale };
}

/** Fingers down, moved together in steps, and lifted. */
async function touch(cdp: CDPSession, paths: [Point, Point][], steps = 10) {
  const at = (t: number) =>
    paths.map(([from, to], id) => ({
      id,
      x: from.x + (to.x - from.x) * t,
      y: from.y + (to.y - from.y) * t,
    }));
  await cdp.send('Input.dispatchTouchEvent', {
    type: 'touchStart',
    touchPoints: at(0),
  });
  for (let i = 1; i <= steps; i++)
    await cdp.send('Input.dispatchTouchEvent', {
      type: 'touchMove',
      touchPoints: at(i / steps),
    });
  await cdp.send('Input.dispatchTouchEvent', {
    type: 'touchEnd',
    touchPoints: [],
  });
}

/** A slide point no shape's box covers on the slide at `index`. */
async function emptyPoint(page: Page, index = 0) {
  const deck = await outline(page);
  const shapes = deck.slides[index].shapes;
  for (let y = 40; y < deck.height - 20; y += 20)
    for (let x = 40; x < deck.width - 40; x += 20)
      if (
        !shapes.some(
          (s) =>
            x >= s.x - 10 &&
            x <= s.x + s.w + 10 &&
            y >= s.y - 10 &&
            y <= s.y + s.h + 10
        )
      )
        return screen(page, x, y);
  throw new Error(`Slide ${index + 1} has no empty point.`);
}

const title = async (page: Page) =>
  (await outline(page)).slides[0].shapes.find((s) => s.id === 2)!;

test('a finger selects, moves and resizes a shape', async ({ context }) => {
  const { page, cdp } = await tablet(context);
  const before = await title(page);
  const at = await screen(page, before.x + 40, before.y + before.h / 2);
  await page.touchscreen.tap(at.x, at.y);
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
  // Handles grow for a finger, each with a 44px target.
  // (Smaller than 44px on a short box, so its middle is left to move it by.)
  const target = await page.getByTestId('pptx-handle-target-se').boundingBox();
  expect(Math.round(target!.width)).toBeGreaterThanOrEqual(24);

  await touch(cdp, [[at, { x: at.x + 60, y: at.y + 40 }]]);
  await expect
    .poll(async () => (await title(page)).x)
    .toBeGreaterThan(before.x + 20);
  const moved = await title(page);

  const se = (await page.getByTestId('pptx-handle-target-se').boundingBox())!;
  const corner = { x: se.x + se.width / 2, y: se.y + se.height / 2 };
  await touch(cdp, [[corner, { x: corner.x + 50, y: corner.y + 30 }]]);
  await expect
    .poll(async () => (await title(page)).w)
    .toBeGreaterThan(moved.w + 20);
});

test('two fingers pinch the slide to zoom; a double tap fits it again', async ({
  context,
}) => {
  const { page, cdp } = await tablet(context);
  const before = (await page.getByTestId('pptx-stage').boundingBox())!;
  const empty = await screen(page, 900, 500);
  await touch(cdp, [
    [
      { x: empty.x - 30, y: empty.y },
      { x: empty.x - 120, y: empty.y },
    ],
    [
      { x: empty.x + 30, y: empty.y },
      { x: empty.x + 120, y: empty.y },
    ],
  ]);
  await expect
    .poll(
      async () => (await page.getByTestId('pptx-stage').boundingBox())!.width
    )
    .toBeGreaterThan(before.width * 1.5);

  const host = (await page.getByTestId('pptx-stage-host').boundingBox())!;
  const corner = { x: host.x + 6, y: host.y + host.height - 6 };
  await page.touchscreen.tap(corner.x, corner.y);
  await page.touchscreen.tap(corner.x, corner.y);
  await expect
    .poll(
      async () => (await page.getByTestId('pptx-stage').boundingBox())!.width
    )
    .toBeCloseTo(before.width, 0);
});

test('a swipe outside the shapes turns the slide', async ({ context }) => {
  const { page, cdp } = await tablet(context);
  const host = (await page.getByTestId('pptx-stage-host').boundingBox())!;
  const y = host.y + host.height - 12;
  const right = { x: host.x + host.width - 20, y };
  const left = { x: host.x + 20, y };
  await touch(cdp, [[right, left]]);
  await expect(page.getByTestId('pptx-thumbnail').nth(1)).toHaveAttribute(
    'aria-current',
    'true'
  );
  await touch(cdp, [[left, right]]);
  await expect(page.getByTestId('pptx-thumbnail').nth(0)).toHaveAttribute(
    'aria-current',
    'true'
  );
});

test('pinching and swiping on the slide keep the selection; a long press opens the slide menu', async ({
  context,
}) => {
  const { page, cdp } = await tablet(context);
  const t = await title(page);
  const at = await screen(page, t.x + 40, t.y + t.h / 2);
  await page.touchscreen.tap(at.x, at.y);
  await expect(page.getByTestId('pptx-selection')).toBeVisible();

  const empty = await emptyPoint(page);
  // Two fingers on the slide itself, outside the shapes.
  await touch(cdp, [
    [
      { x: empty.x - 20, y: empty.y },
      { x: empty.x - 80, y: empty.y },
    ],
    [
      { x: empty.x + 20, y: empty.y },
      { x: empty.x + 80, y: empty.y },
    ],
  ]);
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
  // Back to fit, then a swipe across the slide's empty area.
  await page.getByTestId('pptx-zoom').click();
  const fitted = await emptyPoint(page);
  await page.touchscreen.tap(at.x, at.y);
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
  await touch(cdp, [[fitted, { x: fitted.x - 200, y: fitted.y }]]);
  await expect(page.getByTestId('pptx-thumbnail').nth(1)).toHaveAttribute(
    'aria-current',
    'true'
  );
  // No menu was left behind by the gestures.
  await page.waitForTimeout(900);
  await expect(page.getByRole('menu')).toHaveCount(0);

  // A held finger outside the shapes opens the slide's menu.
  const held = await emptyPoint(page, 1);
  await cdp.send('Input.dispatchTouchEvent', {
    type: 'touchStart',
    touchPoints: [{ x: held.x, y: held.y }],
  });
  await page.waitForTimeout(1500);
  await cdp.send('Input.dispatchTouchEvent', {
    type: 'touchEnd',
    touchPoints: [],
  });
  await expect(
    page.getByRole('menuitem', { name: 'Format background…' })
  ).toBeVisible();
});

test('text on touch: a double tap or a held finger selects a word, with knobs and a bar', async ({
  context,
}) => {
  const { page, cdp } = await tablet(context);
  const t = await title(page);
  const at = await screen(page, t.x + t.w / 2, t.y + t.h / 2);
  // A tap selects the box; a double tap edits it, selecting the word.
  await page.touchscreen.tap(at.x, at.y);
  await page.waitForTimeout(150);
  await page.touchscreen.tap(at.x, at.y);
  await expect(page.getByTestId('pptx-selection-end-start')).toBeVisible();
  await expect(page.getByTestId('pptx-text-touch-bar')).toBeVisible();
  const first = (await page
    .getByTestId('pptx-selection-end-end')
    .boundingBox())!;

  // A finger held on another word, near the end of the title, selects it.
  const later = await screen(page, t.x + t.w * 0.75, t.y + t.h / 2);
  await cdp.send('Input.dispatchTouchEvent', {
    type: 'touchStart',
    touchPoints: [{ x: later.x, y: later.y }],
  });
  await page.waitForTimeout(700);
  await cdp.send('Input.dispatchTouchEvent', {
    type: 'touchEnd',
    touchPoints: [],
  });
  await expect
    .poll(
      async () =>
        (await page.getByTestId('pptx-selection-end-end').boundingBox())!.x
    )
    .toBeGreaterThan(first.x + 10);
  // No menu: the press was the word's.
  await page.waitForTimeout(500);
  await expect(page.getByRole('menu')).toHaveCount(0);

  // The start knob dragged back to the box's start grows the selection.
  const knob = (await page
    .getByTestId('pptx-selection-end-start')
    .locator('circle')
    .last()
    .boundingBox())!;
  const from = { x: knob.x + knob.width / 2, y: knob.y + knob.height / 2 };
  const boxStart = await screen(page, t.x + 4, t.y + t.h / 2);
  // Rested on the knob first: a held knob is dragged, not a word press.
  await cdp.send('Input.dispatchTouchEvent', {
    type: 'touchStart',
    touchPoints: [from],
  });
  await page.waitForTimeout(600);
  for (let i = 1; i <= 10; i++)
    await cdp.send('Input.dispatchTouchEvent', {
      type: 'touchMove',
      touchPoints: [
        { x: from.x + ((boxStart.x - from.x) * i) / 10, y: from.y },
      ],
    });
  await cdp.send('Input.dispatchTouchEvent', {
    type: 'touchEnd',
    touchPoints: [],
  });
  await expect
    .poll(
      async () =>
        (await page.getByTestId('pptx-selection-end-start').boundingBox())!.x
    )
    .toBeLessThan(first.x - 40);

  // Select all from the bar selects the whole title and keeps the editing:
  // from a word in the middle, both ends move out.
  await cdp.send('Input.dispatchTouchEvent', {
    type: 'touchStart',
    touchPoints: [{ x: at.x, y: at.y }],
  });
  await page.waitForTimeout(700);
  await cdp.send('Input.dispatchTouchEvent', {
    type: 'touchEnd',
    touchPoints: [],
  });
  // The middle word is selected again: its end is where it was first.
  await expect
    .poll(async () =>
      Math.abs(
        (await page.getByTestId('pptx-selection-end-end').boundingBox())!.x -
          first.x
      )
    )
    .toBeLessThan(5);
  const startBefore = (await page
    .getByTestId('pptx-selection-end-start')
    .boundingBox())!.x;
  const endBefore = (await page
    .getByTestId('pptx-selection-end-end')
    .boundingBox())!.x;
  await page
    .getByTestId('pptx-text-touch-bar')
    .getByRole('button', { name: 'Select all' })
    .tap();
  await expect
    .poll(
      async () =>
        (await page.getByTestId('pptx-selection-end-end').boundingBox())!.x
    )
    .toBeGreaterThan(endBefore + 10);
  expect(
    (await page.getByTestId('pptx-selection-end-start').boundingBox())!.x
  ).toBeLessThan(startBefore - 10);
  await expect(page.getByTestId('pptx-text-touch-bar')).toBeVisible();
});

test('editing text by touch on a narrow stage zooms in on the box', async ({
  context,
}) => {
  const page = await context.newPage();
  await page.setViewportSize({ width: 393, height: 852 });
  await page.goto(`/?deck=${encodeURIComponent(KITCHEN_SINK)}&autosave=0`);
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
  const before = (await page.getByTestId('pptx-stage').boundingBox())!;
  const t = await title(page);
  const at = await screen(page, t.x + t.w / 2, t.y + t.h / 2);
  await page.touchscreen.tap(at.x, at.y);
  await page.waitForTimeout(150);
  await page.touchscreen.tap(at.x, at.y);
  await expect
    .poll(
      async () => (await page.getByTestId('pptx-stage').boundingBox())!.width
    )
    .toBeGreaterThan(before.width * 1.5);
  // The box is in view.
  await expect(page.getByTestId('pptx-selection-end-start')).toBeInViewport();
  // The keyboard (a shorter window) keeps the selection in view.
  await page.setViewportSize({ width: 393, height: 420 });
  await expect(page.getByTestId('pptx-selection-end-end')).toBeInViewport();
});

test('a tap on a selected text shape edits it with the caret there', async ({
  context,
}) => {
  const { page } = await tablet(context);
  const t = await title(page);
  const text = t.paragraphs?.[0]?.text ?? '';
  // Inside the title's text, clear of the handles on its edges.
  const at = await screen(page, t.x + t.w / 2, t.y + t.h * 0.4);
  // A first tap only selects.
  await page.touchscreen.tap(at.x, at.y);
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
  await expect(page.getByTestId('pptx-caret')).toHaveCount(0);
  // A tap on it once selected puts the caret where the finger was.
  await page.waitForTimeout(500);
  await page.touchscreen.tap(at.x, at.y);
  const caret = page.getByTestId('pptx-caret');
  await expect(caret).toBeAttached();
  const box = (await caret.boundingBox())!;
  expect(Math.abs(box.x - at.x)).toBeLessThan(30);
  await page.keyboard.type('!');
  await expect
    .poll(async () => (await title(page)).paragraphs?.[0]?.text?.length)
    .toBe(text.length + 1);
});
