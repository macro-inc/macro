import { expect, type Page, test } from '@playwright/test';

/**
 * A swipe row keeps the whole of what it holds when it narrows in place, as a
 * channel's touch timeline does when the phone turns from landscape to
 * portrait: WebKit kept a row whose grid item could shrink below its content
 * at its old height, and the message, centered in it, lost its author line and
 * its last lines. The row still folds away when a list drops it, and unfolds
 * when the list keeps it after all.
 */

// The first load transforms the app's modules, which can take most of a minute.
test.describe.configure({ timeout: 90_000 });

const PAGE = '/swipe-row-reflow.html';
const ROWS = ['short', 'long', 'medium'];

/**
 * How far each row cuts its message, top and bottom: the row and its swipe
 * content both hide what overflows them. Spare room around the message is 0.
 */
async function clipping(page: Page) {
  return page.evaluate((rows) => {
    return rows.map((id) => {
      const message = document.querySelector(`[data-testid="${id}-message"]`);
      const content = message?.closest('[data-swipe-content]');
      const row = message?.closest('[data-swipe-row]');
      if (!message || !content || !row)
        throw new Error(`${id} is not rendered`);
      const m = message.getBoundingClientRect();
      const boxes = [content, row].map((box) => box.getBoundingClientRect());
      return {
        id,
        top: Math.round(Math.max(0, ...boxes.map((box) => box.top - m.top))),
        bottom: Math.round(
          Math.max(0, ...boxes.map((box) => m.bottom - box.bottom))
        ),
      };
    });
  }, ROWS);
}

const UNCLIPPED = ROWS.map((id) => ({ id, top: 0, bottom: 0 }));

async function openRows(page: Page) {
  await page.goto(PAGE);
  await expect(page.getByTestId('long-message')).toBeVisible({
    timeout: 60_000,
  });
}

async function rotate(page: Page, width: number, height: number) {
  await page.setViewportSize({ width, height });
  await expect.poll(() => page.evaluate(() => window.innerWidth)).toBe(width);
}

test('a row that narrows in place keeps its whole message', async ({
  page,
}) => {
  await page.setViewportSize({ width: 844, height: 390 });
  await openRows(page);
  await expect.poll(() => clipping(page)).toEqual(UNCLIPPED);
  const landscape = await page.getByTestId('long-message').boundingBox();

  await rotate(page, 390, 844);
  // The message rewrapped onto more lines, so its row has to grow with it.
  const portrait = await page.getByTestId('long-message').boundingBox();
  expect(portrait?.height ?? 0).toBeGreaterThan(landscape?.height ?? 0);
  await expect.poll(() => clipping(page)).toEqual(UNCLIPPED);

  await rotate(page, 844, 390);
  await expect.poll(() => clipping(page)).toEqual(UNCLIPPED);
});

type Frame = { ms: number; height: number; afterAct: boolean };
type Slide = { frames: Frame[]; quarters: number[]; held: number | null };

/**
 * Folds or unfolds the long row and reads its height: right after the list
 * action (`act`), where a row that jumps instead of sliding is already at
 * `end`; at a quarter, half and three quarters of the row's grid transition,
 * by seeking it there and back at once, so no skipped frame can miss them;
 * then on every frame until it reaches `end` (or two seconds pass). Each frame
 * keeps the milliseconds since the action. With `again`, the list asks for the
 * same change once more while the transition is held halfway (`held`).
 */
async function slide(
  page: Page,
  change: 'collapseRow' | 'expandRow',
  end: number,
  again = false
): Promise<Slide> {
  return page.evaluate(
    async ({ name, end, again }) => {
      const row = document.querySelector<HTMLElement>(
        '[data-testid="long"] [data-swipe-row]'
      );
      const act = window[name];
      if (!row || !act) throw new Error('fixture not ready');
      const start = performance.now();
      const frames: Frame[] = [];
      const read = (afterAct = false) => {
        const height = row.getBoundingClientRect().height;
        frames.push({ ms: performance.now() - start, height, afterAct });
        return height;
      };
      read();
      const settled = [Promise.resolve(act('long'))];
      let height = read(true);
      const transition = row
        .getAnimations()
        .find(
          (animation): animation is CSSTransition =>
            animation instanceof CSSTransition &&
            animation.transitionProperty === 'grid-template-rows'
        );
      let quarters: number[] = [];
      let held: number | null = null;
      if (transition) {
        const duration = Number(
          transition.effect?.getComputedTiming().duration ?? 0
        );
        const was = transition.currentTime ?? 0;
        transition.pause();
        const at = (fraction: number) => {
          transition.currentTime = duration * fraction;
          return row.getBoundingClientRect().height;
        };
        quarters = [0.25, 0.5, 0.75].map(at);
        if (again) {
          at(0.5);
          settled.push(Promise.resolve(act('long')));
          held = row.getBoundingClientRect().height;
        }
        transition.currentTime = was;
        transition.play();
      }
      while (
        Math.abs(height - end) >= 0.5 &&
        performance.now() - start < 2_000
      ) {
        await new Promise(requestAnimationFrame);
        height = read();
      }
      await Promise.all(settled);
      return { frames, quarters, held };
    },
    { name: change, end, again }
  );
}

/**
 * The row slides the whole way: not at `end` right after a list action; at
 * each seeked quarter of its transition partway and further along than at the
 * one before; always moving toward `end` from frame to frame; and only there
 * once most of its 250 ms transition has run. Wall time and seeked times, not
 * a step size per frame, because a loaded machine skips frames.
 */
function expectSlide({ frames, quarters, held }: Slide, end: number) {
  const from = frames[0]?.height ?? end;
  const toward = end === 0 ? -1 : 1;
  const jumps = frames.filter(
    (frame) => frame.afterAct && Math.abs(frame.height - end) < 0.5
  );
  expect(jumps).toEqual([]);
  expect(quarters).toHaveLength(3);
  let previous = from;
  for (const height of quarters) {
    expect((height - previous) * toward).toBeGreaterThan(0.5);
    expect((end - height) * toward).toBeGreaterThan(0.5);
    previous = height;
  }
  // A repeated request mid-slide leaves the row where it was.
  if (held !== null) expect(held).toBeCloseTo(quarters[1] ?? 0, 0);
  for (const [i, frame] of frames.slice(1).entries()) {
    const step = frame.height - (frames[i]?.height ?? frame.height);
    expect(step * toward).toBeGreaterThanOrEqual(-0.5);
  }
  const last = frames.at(-1);
  expect(last?.height).toBeCloseTo(end, 0);
  expect(last?.ms).toBeGreaterThanOrEqual(150);
}

test('a row folds away and unfolds again over frames', async ({ page }) => {
  await openRows(page);
  const full =
    (await page.getByTestId('long').locator('[data-swipe-row]').boundingBox())
      ?.height ?? 0;
  expect(full).toBeGreaterThan(0);

  expectSlide(await slide(page, 'collapseRow', 0), 0);

  // A list that keeps the row after all slides it open, not in one jump.
  expectSlide(await slide(page, 'expandRow', full), full);
  await expect.poll(() => clipping(page)).toEqual(UNCLIPPED);

  // Two list actions that each keep the row leave it sliding open.
  expectSlide(await slide(page, 'collapseRow', 0), 0);
  const repeated = await slide(page, 'expandRow', full, true);
  expect(repeated.held).not.toBeNull();
  expectSlide(repeated, full);
  await expect.poll(() => clipping(page)).toEqual(UNCLIPPED);
});
