import { expect, type Page, test } from '@playwright/test';

/**
 * Dragging, resizing and turning a shape: mid-drag the shape is drawn once
 * (the backdrop shows nothing where it started), the selection frame sits on
 * its pixels, the main thread stays free, and the committed render replaces
 * the preview without a flash.
 */

const KITCHEN_SINK = 'generated/kitchen-sink-financial.pptx';
/** Slide 1's logo (a cropped picture) and its subtitle (a text box). */
const LOGO = 5;
const SUBTITLE = 3;

interface Point {
  x: number;
  y: number;
}

async function open(page: Page) {
  await page.goto(`/?deck=${encodeURIComponent(KITCHEN_SINK)}&autosave=0`);
  await expect(page.getByTestId('pptx-editor')).toBeVisible();
  await expect(page.getByTestId('pptx-thumbnail').first()).toBeVisible();
  // The first base render is on screen.
  await expect.poll(() => differenceFromRender(page)).toBeLessThan(1);
}

async function shape(page: Page, id: number) {
  const found = await page.evaluate(async (id) => {
    const engine = window.pptxFixture.engine();
    if (!engine) throw new Error('No presentation is open.');
    const deck = await engine.outline();
    return deck.slides[0].shapes.find((s) => s.id === id);
  }, id);
  if (!found) throw new Error(`No shape ${id} on slide 1.`);
  return found;
}

async function deckWidth(page: Page) {
  return page.evaluate(async () => {
    const engine = window.pptxFixture.engine();
    if (!engine) throw new Error('No presentation is open.');
    return (await engine.outline()).width;
  });
}

/** Screen position of a slide point. */
async function screen(page: Page, p: Point) {
  const box = await page.getByTestId('pptx-stage').boundingBox();
  if (!box) throw new Error('The stage is not visible.');
  const scale = box.width / (await deckWidth(page));
  return { x: box.x + p.x * scale, y: box.y + p.y * scale };
}

/** The selection frame's corners, in slide points. */
async function frame(page: Page): Promise<Point[]> {
  const points = await page
    .getByTestId('pptx-selection')
    .getAttribute('points');
  return (points ?? '')
    .trim()
    .split(/\s+/)
    .map((pair) => {
      const [x, y] = pair.split(',').map(Number);
      return { x, y };
    });
}

/**
 * Where the shape's pixels are on screen while a layer carries it: the ink
 * of the layer canvas, through its CSS transform, as a box in slide points.
 * `null` while no layer is shown.
 */
async function layerInk(page: Page, width: number) {
  return page.getByTestId('pptx-layer-canvas').evaluate((node, width) => {
    const canvas = node as HTMLCanvasElement;
    if (canvas.hidden || canvas.width < 2) return null;
    const ctx = canvas.getContext('2d');
    if (!ctx) return null;
    const { data } = ctx.getImageData(0, 0, canvas.width, canvas.height);
    let [x0, y0, x1, y1] = [Infinity, Infinity, -Infinity, -Infinity];
    for (let y = 0; y < canvas.height; y++) {
      for (let x = 0; x < canvas.width; x++) {
        if (data[(y * canvas.width + x) * 4 + 3] < 128) continue;
        x0 = Math.min(x0, x);
        y0 = Math.min(y0, y);
        x1 = Math.max(x1, x + 1);
        y1 = Math.max(y1, y + 1);
      }
    }
    if (x0 === Infinity) return null;
    const stage = canvas.parentElement?.getBoundingClientRect();
    if (!stage) return null;
    const cssPerPoint = stage.width / width;
    const pointsPerPixel = width / canvas.width;
    const m = new DOMMatrix(getComputedStyle(canvas).transform);
    const corners = [
      [x0, y0],
      [x1, y0],
      [x1, y1],
      [x0, y1],
    ].map(([x, y]) => {
      const p = m.transformPoint({
        x: x * pointsPerPixel * cssPerPoint,
        y: y * pointsPerPixel * cssPerPoint,
      });
      return { x: p.x / cssPerPoint, y: p.y / cssPerPoint };
    });
    return {
      corners,
      scale: Math.hypot(m.a, m.b),
    };
  }, width);
}

const bounds = (points: Point[]) => ({
  x0: Math.min(...points.map((p) => p.x)),
  y0: Math.min(...points.map((p) => p.y)),
  x1: Math.max(...points.map((p) => p.x)),
  y1: Math.max(...points.map((p) => p.y)),
});

/**
 * Mean per-channel difference (0-255) between the stage's slide canvas and
 * a fresh engine render of the whole slide, or of everything `without` a
 * shape, over the slide or a region of it (slide points).
 */
async function differenceFromRender(
  page: Page,
  options: {
    without?: number;
    region?: { x: number; y: number; w: number; h: number };
  } = {}
) {
  return page
    .getByTestId('pptx-slide-canvas')
    .evaluate(async (node, options) => {
      const canvas = node as HTMLCanvasElement;
      const engine = window.pptxFixture.engine();
      const ctx = canvas.getContext('2d');
      if (!engine || !ctx || canvas.width < 2) return 255;
      const deck = await engine.outline();
      const bitmap =
        options.without === undefined
          ? await engine.render(0, canvas.width)
          : await engine.renderLayer(
              0,
              canvas.width,
              'without',
              options.without
            );
      const reference = new OffscreenCanvas(canvas.width, canvas.height);
      const rctx = reference.getContext('2d');
      if (!rctx) return 255;
      rctx.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
      bitmap.close();
      const k = canvas.width / deck.width;
      const r = options.region ?? { x: 0, y: 0, w: deck.width, h: deck.height };
      const x = Math.max(0, Math.floor(r.x * k));
      const y = Math.max(0, Math.floor(r.y * k));
      const w = Math.min(canvas.width - x, Math.ceil(r.w * k));
      const h = Math.min(canvas.height - y, Math.ceil(r.h * k));
      if (w <= 0 || h <= 0) return 0;
      const a = ctx.getImageData(x, y, w, h).data;
      const b = rctx.getImageData(x, y, w, h).data;
      let total = 0;
      for (let i = 0; i < a.length; i += 4) {
        total +=
          Math.abs(a[i] - b[i]) +
          Math.abs(a[i + 1] - b[i + 1]) +
          Math.abs(a[i + 2] - b[i + 2]);
      }
      return total / ((a.length / 4) * 3);
    }, options);
}

/** Records main-thread work while the pointer moves. */
async function recordMainThread(page: Page) {
  await page.evaluate(() => {
    const existing = (
      window as unknown as {
        dragRecord?: { handlers: number[]; long: number[] };
      }
    ).dragRecord;
    if (existing) {
      existing.handlers.length = 0;
      existing.long.length = 0;
      return;
    }
    const record = { handlers: [] as number[], long: [] as number[], t0: 0 };
    (window as unknown as { dragRecord: typeof record }).dragRecord = record;
    window.addEventListener(
      'pointermove',
      () => {
        record.t0 = performance.now();
      },
      { capture: true }
    );
    // Window bubbling runs after the stage's delegated handlers.
    window.addEventListener('pointermove', () => {
      record.handlers.push(performance.now() - record.t0);
    });
    new PerformanceObserver((list) => {
      for (const entry of list.getEntries()) record.long.push(entry.duration);
    }).observe({ type: 'longtask' });
  });
}

async function mainThread(page: Page) {
  return page.evaluate(
    () =>
      (
        window as unknown as {
          dragRecord: { handlers: number[]; long: number[] };
        }
      ).dragRecord
  );
}

/** The layer canvas's CSS transform in slide points, or null when hidden. */
async function layerMatrix(page: Page, width: number) {
  return page.getByTestId('pptx-layer-canvas').evaluate((node, width) => {
    const canvas = node as HTMLCanvasElement;
    const stage = canvas.parentElement?.getBoundingClientRect();
    if (canvas.hidden || !stage) return null;
    const m = new DOMMatrix(getComputedStyle(canvas).transform);
    const k = stage.width / width;
    return { a: m.a, b: m.b, c: m.c, d: m.d, e: m.e / k, f: m.f / k };
  }, width);
}

/**
 * The frame sits on the shape's pixels: the layer, rendered with the shape
 * in its `origin` box, carries that box exactly onto the frame.
 */
async function expectGlued(
  page: Page,
  width: number,
  origin: { x: number; y: number; w: number; h: number }
) {
  const m = await layerMatrix(page, width);
  expect(m, 'a layer carries the shape').not.toBeNull();
  const carried = [
    { x: origin.x, y: origin.y },
    { x: origin.x + origin.w, y: origin.y },
    { x: origin.x + origin.w, y: origin.y + origin.h },
    { x: origin.x, y: origin.y + origin.h },
  ].map((p) => ({
    x: m!.a * p.x + m!.c * p.y + m!.e,
    y: m!.b * p.x + m!.d * p.y + m!.f,
  }));
  const shown = await frame(page);
  expect(shown).toHaveLength(4);
  shown.forEach((p, i) => {
    expect(Math.abs(p.x - carried[i].x)).toBeLessThan(0.5);
    expect(Math.abs(p.y - carried[i].y)).toBeLessThan(0.5);
  });
}

async function expectCommitted(page: Page) {
  await expect(page.getByTestId('pptx-layer-canvas')).toBeHidden();
  await expect.poll(() => differenceFromRender(page)).toBeLessThan(1);
}

test('a moved picture is drawn once, under its frame, at frame rate', async ({
  page,
}) => {
  await open(page);
  const width = await deckWidth(page);
  const logo = await shape(page, LOGO);
  const start = await screen(page, {
    x: logo.x + logo.w / 2,
    y: logo.y + logo.h / 2,
  });
  await page.mouse.click(start.x, start.y);
  await expect(page.getByTestId('pptx-selection')).toBeVisible();
  await recordMainThread(page);
  const begun = Date.now();

  await page.mouse.move(start.x, start.y);
  await page.mouse.down();
  const k =
    (await screen(page, { x: 1, y: 0 })).x -
    (await screen(page, { x: 0, y: 0 })).x;
  await page.mouse.move(start.x - 60 * k, start.y + 50 * k, { steps: 10 });
  await expect.poll(() => layerMatrix(page, width)).not.toBeNull();
  const lifted = await mainThread(page);
  test.info().annotations.push({
    type: 'lift',
    description: `layer on screen ${Date.now() - begun} ms after the press; longest handler ${Math.max(...lifted.handlers).toFixed(1)} ms; long tasks ${JSON.stringify(lifted.long)}`,
  });
  expect(lifted.long).toEqual([]);
  // The pointer moving on: nothing but the compositor works. (Sampling the
  // canvases below runs on the main thread, so it's measured before.)
  await recordMainThread(page);
  for (let i = 1; i <= 20; i++) {
    await page.mouse.move(
      start.x - (60 + 5 * i) * k,
      start.y + (50 + 4 * i) * k
    );
  }
  const work = await mainThread(page);
  expect(work.handlers.length).toBeGreaterThanOrEqual(20);
  expect(Math.max(...work.handlers)).toBeLessThan(16);
  expect(work.long).toEqual([]);
  for (let i = 1; i <= 6; i++) {
    await page.mouse.move(
      start.x - (60 + 25 * i) * k,
      start.y + (50 + 20 * i) * k,
      {
        steps: 4,
      }
    );
    await expectGlued(page, width, logo);
    // Drawn once: where it started, the stage shows what's behind it.
    expect(
      await differenceFromRender(page, {
        without: LOGO,
        region: { x: logo.x, y: logo.y, w: logo.w, h: logo.h },
      })
    ).toBeLessThan(2);
  }
  await page.mouse.up();
  await expectCommitted(page);
  const moved = await shape(page, LOGO);
  expect(moved.x).toBeLessThan(logo.x - 150);
  expect(moved.y).toBeGreaterThan(logo.y + 100);
  // The frame ends on the committed box.
  const end = bounds(await frame(page));
  expect(end.x0).toBeCloseTo(moved.x, 0);
  expect(end.y0).toBeCloseTo(moved.y, 0);
});

test('a resized text box reflows under its frame while dragged', async ({
  page,
}) => {
  await open(page);
  const width = await deckWidth(page);
  const box = await shape(page, SUBTITLE);
  const at = await screen(page, { x: box.x + box.w / 2, y: box.y + box.h / 2 });
  await page.mouse.click(at.x, at.y);
  const handle = await page.getByTestId('pptx-handle-e').boundingBox();
  if (!handle) throw new Error('The resize handle is not visible.');
  const grip = {
    x: handle.x + handle.width / 2,
    y: handle.y + handle.height / 2,
  };
  const k =
    (await screen(page, { x: 1, y: 0 })).x -
    (await screen(page, { x: 0, y: 0 })).x;
  await recordMainThread(page);

  await page.mouse.move(grip.x, grip.y);
  await page.mouse.down();
  await page.mouse.move(grip.x - 300 * k, grip.y, { steps: 12 });
  // The layer is rendered again at the new size: text rewraps rather than
  // being squeezed, so the layer ends up unscaled.
  await expect
    .poll(async () => (await layerInk(page, width))?.scale ?? 0, {
      timeout: 10_000,
    })
    .toBeCloseTo(1, 2);
  const narrow = bounds(await frame(page));
  expect(narrow.x1 - narrow.x0).toBeCloseTo(box.w - 300, 0);
  const ink = await layerInk(page, width);
  const inked = bounds(ink!.corners);
  // Rewrapped onto more lines, inside the narrower frame.
  expect(inked.x0).toBeGreaterThanOrEqual(narrow.x0 - 1);
  expect(inked.x1).toBeLessThanOrEqual(narrow.x1 + 1);
  const work = await mainThread(page);
  expect(Math.max(...work.handlers)).toBeLessThan(16);
  expect(work.long).toEqual([]);

  await page.mouse.up();
  await expectCommitted(page);
  expect((await shape(page, SUBTITLE)).w).toBeCloseTo(box.w - 300, 0);
});

test('a turned picture stays inside its frame and lands without a flash', async ({
  page,
}) => {
  await open(page);
  const width = await deckWidth(page);
  const logo = await shape(page, LOGO);
  const centre = { x: logo.x + logo.w / 2, y: logo.y + logo.h / 2 };
  const at = await screen(page, centre);
  await page.mouse.click(at.x, at.y);
  const grip = await page.getByTestId('pptx-rotate-handle').boundingBox();
  if (!grip) throw new Error('The rotation handle is not visible.');
  const k =
    (await screen(page, { x: 1, y: 0 })).x -
    (await screen(page, { x: 0, y: 0 })).x;

  await page.mouse.move(grip.x + grip.width / 2, grip.y + grip.height / 2);
  await page.mouse.down();
  // A quarter turn clockwise: the pointer ends right of the centre.
  await page.mouse.move(at.x + 120 * k, at.y, { steps: 10 });
  await expect.poll(() => layerMatrix(page, width)).not.toBeNull();
  await expectGlued(page, width, logo);
  expect(
    await differenceFromRender(page, {
      without: LOGO,
      region: { x: logo.x, y: logo.y, w: logo.w, h: logo.h },
    })
  ).toBeLessThan(2);

  await page.mouse.up();
  await expectCommitted(page);
  expect((await shape(page, LOGO)).rotation).toBeCloseTo(90, 0);
});
