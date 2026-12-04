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

const title = async (page: Page) =>
  (await outline(page)).slides[0].shapes.find((s) => s.id === 2)!;

test('a finger selects, moves and resizes a shape', async ({ context }) => {
  const { page, cdp } = await tablet(context);
  const before = await title(page);
  const at = await screen(page, before.x + 40, before.y + before.h / 2);
  await page.touchscreen.tap(at.x, at.y);
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
  // Handles grow for a finger, each with a 44px target.
  const target = await page.getByTestId('pptx-handle-target-se').boundingBox();
  expect(Math.round(target!.width)).toBe(44);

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
  // Nothing was selected by the pinch.
  await expect(page.getByTestId('pptx-selection')).toHaveCount(0);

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
