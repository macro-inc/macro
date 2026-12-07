import { expect, type Locator, type Page, test } from '@playwright/test';
import { CALENDAR_PAGER_BROWSER_PORT } from './port';

declare global {
  interface Window {
    framesSampled: number;
    blankFrames: string[];
  }
}

const BASE = `http://127.0.0.1:${CALENDAR_PAGER_BROWSER_PORT}/`;
// Wednesday 2 January 2030: its week starts on Sunday 30 December 2029.
const OPENED = new Date(2030, 0, 2, 10);

test.beforeEach(async ({ page }) => {
  // A running clock: the pager settles a gesture once `Date.now()` moves on.
  await page.clock.setSystemTime(OPENED);
});

const activePage = (page: Page) =>
  page.locator('.snap-pager-page[aria-hidden="false"]');
const builtPages = (page: Page) => page.locator('.snap-pager-page:has(.fc)');
const firstDate = (frame: Locator) =>
  frame.locator('[data-date]').first().getAttribute('data-date');
const builtDates = (page: Page) =>
  page.evaluate(() =>
    [...document.querySelectorAll('.snap-pager-page')]
      .filter((frame) => frame.querySelector('.fc'))
      .map((frame) =>
        frame.querySelector('[data-date]')?.getAttribute('data-date')
      )
  );
const runIdle = (page: Page) =>
  page.evaluate(() => window.pagerFixture.runIdle());

async function open(page: Page, query: string) {
  await page.goto(`${BASE}?${query}`);
  // A cold dev server's first load takes longer than an expectation's wait.
  await expect(activePage(page).locator('.fc')).toBeVisible({
    timeout: 30_000,
  });
}

/**
 * Records, after each painted frame, every page frame on screen that holds no
 * grid: what a reader would see as a blank page.
 */
async function sampleFrames(page: Page) {
  await page.evaluate(() => {
    window.framesSampled = 0;
    window.blankFrames = [];
    const viewport = document.querySelector('[data-pager]');
    if (!viewport) throw new Error('No pager');
    const check = () => {
      window.framesSampled += 1;
      const box = viewport.getBoundingClientRect();
      for (const frame of document.querySelectorAll('.snap-pager-page')) {
        const rect = frame.getBoundingClientRect();
        const shown =
          Math.min(rect.right, box.right) - Math.max(rect.left, box.left);
        if (shown > 1 && !frame.querySelector('.fc'))
          window.blankFrames.push(`${Math.round(shown)}px`);
      }
    };
    const onFrame = () => {
      setTimeout(check);
      requestAnimationFrame(onFrame);
    };
    requestAnimationFrame(onFrame);
  });
}

async function expectNoBlankFrames(page: Page) {
  const { sampled, blank } = await page.evaluate(() => ({
    sampled: window.framesSampled,
    blank: window.blankFrames,
  }));
  expect(sampled).toBeGreaterThan(0);
  expect(blank).toEqual([]);
}

test('opening builds only the visible page, then its neighbours nearest first, the next one first', async ({
  page,
}) => {
  await open(page, 'idle=held');
  await expect(builtPages(page)).toHaveCount(1);
  expect(await firstDate(activePage(page))).toBe('2029-12-30');

  const order: (string | null | undefined)[] = [];
  for (let built = 1; built < 7; built += 1) {
    const before = await builtDates(page);
    expect(await runIdle(page)).toBe(true);
    const after = await builtDates(page);
    order.push(after.find((date) => !before.includes(date)));
  }
  expect(order).toEqual([
    '2030-01-06',
    '2029-12-23',
    '2030-01-13',
    '2029-12-16',
    '2030-01-20',
    '2029-12-09',
  ]);
  // The last idle finds every page built and stops asking.
  expect(await runIdle(page)).toBe(true);
  expect(await runIdle(page)).toBe(false);
});

test('every page is built once the page is idle', async ({ page }) => {
  await open(page, '');
  await expect(builtPages(page)).toHaveCount(7);
});

test('Next, Previous and Today right after opening land on a built page', async ({
  page,
}) => {
  await open(page, 'idle=held');
  await sampleFrames(page);

  await page.getByRole('button', { name: 'Next' }).click();
  await expect.poll(() => firstDate(activePage(page))).toBe('2030-01-06');
  for (const date of ['2029-12-30', '2029-12-23', '2029-12-16']) {
    await page.getByRole('button', { name: 'Previous' }).click();
    await expect.poll(() => firstDate(activePage(page))).toBe(date);
  }
  await page.getByRole('button', { name: 'Today' }).click();
  await expect.poll(() => firstDate(activePage(page))).toBe('2029-12-30');

  await expectNoBlankFrames(page);
  // Only the pages shown were built; the rest still wait for idle time.
  await expect(builtPages(page)).toHaveCount(4);
});

const viewButton = (page: Page, name: string) =>
  page.getByRole('button', { name, exact: true });
const hourScroller = (frame: Locator) =>
  frame.locator('.fc-timegrid .fc-scroller-harness-liquid > .fc-scroller');

test('changing the view builds only the visible page, on the date shown', async ({
  page,
}) => {
  await open(page, 'idle=held');
  for (let built = 1; built <= 7; built += 1)
    expect(await runIdle(page)).toBe(true);
  await expect(builtPages(page)).toHaveCount(7);
  for (const date of ['2030-01-06', '2030-01-13']) {
    await page.getByRole('button', { name: 'Next' }).click();
    await expect.poll(() => firstDate(activePage(page))).toBe(date);
  }

  // Two weeks on from Wednesday 2 January 2030.
  for (const [view, grid, date] of [
    ['day', '.fc-timeGridDay-view', '2030-01-16'],
    ['month', '.fc-dayGridMonth-view', '2029-12-30'],
    ['week', '.fc-timeGridWeek-view', '2030-01-13'],
  ]) {
    await viewButton(page, view).click();
    await expect(activePage(page).locator(grid)).toBeVisible();
    expect(await firstDate(activePage(page))).toBe(date);
    await expect(builtPages(page)).toHaveCount(1);
  }

  // The others follow in idle time, in the new view.
  expect(await runIdle(page)).toBe(true);
  await expect(
    page.locator('.snap-pager-page .fc-timeGridWeek-view')
  ).toHaveCount(2);
});

test('a page turn right after changing the view lands on a built page', async ({
  page,
}) => {
  await open(page, 'idle=held');
  await sampleFrames(page);

  await viewButton(page, 'month').click();
  await page.getByRole('button', { name: 'Next' }).click();
  await expect.poll(() => firstDate(activePage(page))).toBe('2030-01-27');
  await expect(activePage(page).locator('.fc-dayGridMonth-view')).toBeVisible();
  await page.getByRole('button', { name: 'Previous' }).click();
  await expect.poll(() => firstDate(activePage(page))).toBe('2029-12-30');

  await expectNoBlankFrames(page);
  await expect(builtPages(page)).toHaveCount(2);
});

test('the hour scrolled to survives a view change', async ({ page }) => {
  await open(page, '');
  await hourScroller(activePage(page)).evaluate((scroller) => {
    scroller.scrollTop = 300;
    scroller.dispatchEvent(new Event('scroll'));
  });

  await viewButton(page, 'day').click();
  await expect
    .poll(() =>
      hourScroller(activePage(page)).evaluate((scroller) => scroller.scrollTop)
    )
    .toBe(300);
  await viewButton(page, 'month').click();
  await expect(activePage(page).locator('.fc-dayGridMonth-view')).toBeVisible();
  await viewButton(page, 'week').click();
  await expect
    .poll(() =>
      hourScroller(activePage(page)).evaluate((scroller) => scroller.scrollTop)
    )
    .toBe(300);
});

test.describe('on a phone', () => {
  test.use({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  });

  /** A finger put down `offset` px right of the pager's centre. */
  async function touch(page: Page, offset: number) {
    const box = await page.locator('[data-pager]').boundingBox();
    if (!box) throw new Error('No pager');
    const y = box.y + box.height / 2;
    let x = box.x + box.width / 2 + offset;
    const cdp = await page.context().newCDPSession(page);
    await cdp.send('Input.dispatchTouchEvent', {
      type: 'touchStart',
      touchPoints: [{ x, y, id: 1 }],
    });
    return {
      /** Drags the finger: negative `distance` goes forward. */
      async move(distance: number) {
        const steps = 10;
        for (let step = 1; step <= steps; step += 1)
          await cdp.send('Input.dispatchTouchEvent', {
            type: 'touchMove',
            touchPoints: [{ x: x + (distance * step) / steps, y, id: 1 }],
          });
        x += distance;
      },
      async lift() {
        await cdp.send('Input.dispatchTouchEvent', {
          type: 'touchEnd',
          touchPoints: [],
        });
        await cdp.detach();
      },
    };
  }

  /** A finger dragged across the pager: negative `distance` goes forward. */
  async function swipe(page: Page, distance: number) {
    const finger = await touch(page, -distance / 2);
    await finger.move(distance);
    await finger.lift();
  }

  test('pages built in idle time wait while a finger moves the pager', async ({
    page,
  }) => {
    await open(page, 'idle=held');
    const finger = await touch(page, 60);
    await finger.move(-120);
    // The neighbour the drag shows is built at once.
    await expect(builtPages(page)).toHaveCount(2);

    expect(await runIdle(page)).toBe(true);
    await expect(builtPages(page)).toHaveCount(2);

    await finger.lift();
    await expect
      .poll(() => page.evaluate(() => window.pagerFixture.phase?.()))
      .toBe('idle');
    expect(await runIdle(page)).toBe(true);
    await expect(builtPages(page)).toHaveCount(3);
  });

  test('a swipe right after opening never shows a page that is not built', async ({
    page,
  }) => {
    await open(page, 'idle=held');
    expect(await page.evaluate(() => innerWidth)).toBe(390);
    await expect(builtPages(page)).toHaveCount(1);
    const opened = await firstDate(activePage(page));
    await sampleFrames(page);

    await swipe(page, -240);
    await expect.poll(() => firstDate(activePage(page))).not.toBe(opened);
    const next = await firstDate(activePage(page));
    expect(next && opened && next > opened).toBe(true);

    await swipe(page, 240);
    await expect.poll(() => firstDate(activePage(page))).toBe(opened);
    await swipe(page, 240);
    await expect
      .poll(async () => {
        const date = await firstDate(activePage(page));
        return Boolean(date && opened && date < opened);
      })
      .toBe(true);

    await expectNoBlankFrames(page);
  });
});
