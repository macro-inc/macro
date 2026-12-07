import { expect, type Page, test } from '@playwright/test';

/**
 * Cmd+F over a 100,000-row list paged 100 at a time (`list-find.tsx`): the
 * real find controller, bar, virtualizer and hotkey engine over a synthetic
 * paged source that counts every request. Each scenario prints its numbers
 * as a `FIND-METRIC` line.
 */

const fixture = '/tests/functional/list-find/index.html';
const RUNS = 20;

// The dense-match scenario measures heap growth after a forced collection.
test.use({
  launchOptions: {
    executablePath: process.env.PLAYWRIGHT_CHROMIUM_EXECUTABLE_PATH,
    args: ['--enable-precise-memory-info', '--js-flags=--expose-gc'],
  },
});

type FindRequest = {
  term: string;
  cursor: number;
  aborted: boolean;
  completed: boolean;
};

type Counters = {
  listPages: number;
  gapPages: number;
  gapLoads: number;
  gapLoadsMax: number;
  gapLoadsStarted: number;
  listRefreshes: number;
  findRequests: FindRequest[];
  highlightLatency: number[];
  active: { index: number; at: number }[];
  pageAt: number[];
  focusLatency: number[];
};

declare global {
  interface Window {
    __find: {
      counters: Counters;
      rowCount: () => number;
      scrollTop: () => number;
      count: () => number;
      active: () => { index: number; key?: string; shown: boolean };
      insertRow: (title: string) => void;
      forget: () => void;
      reset: () => void;
    };
  }
}

let pageErrors: string[] = [];

test.afterEach(() => {
  expect(pageErrors).toEqual([]);
});

function metric(name: string, values: Record<string, unknown>) {
  const line = `FIND-METRIC ${JSON.stringify({ scenario: name, ...values })}`;
  console.log(line);
  test.info().annotations.push({ type: 'metric', description: line });
}

const p95 = (values: number[]) => {
  const sorted = [...values].sort((a, b) => a - b);
  return Math.round(sorted[Math.ceil(sorted.length * 0.95) - 1] ?? 0);
};

async function open(page: Page, query = '') {
  pageErrors = [];
  page.on('pageerror', (error) => pageErrors.push(error.message));
  await page.goto(`${fixture}${query}`, { waitUntil: 'networkidle' });
  // The first load of a fresh Vite server transforms the app's modules.
  await expect(page.getByText('Row 0', { exact: true })).toBeVisible({
    timeout: 45000,
  });
}

const counters = (page: Page) => page.evaluate(() => window.__find.counters);
const count = (page: Page) => page.getByTestId('list-find-count');
const field = (page: Page) =>
  page.getByRole('textbox', { name: 'Find in Rows' });

async function openFind(page: Page) {
  await page.getByRole('grid', { name: 'Rows' }).focus();
  await page.keyboard.press('Control+f');
  await expect(field(page)).toBeFocused();
}

/** Types a term and waits for its first page (or none) to settle. */
async function typeTerm(page: Page, term: string) {
  await page.keyboard.type(term);
  await page.waitForTimeout(400);
}

test('S1 opens the bar focused without a request', async ({ page }) => {
  await open(page);
  for (let run = 0; run < RUNS; run += 1) {
    await openFind(page);
    await page.keyboard.press('Escape');
  }
  const result = await counters(page);
  expect(result.findRequests).toEqual([]);
  metric('S1', {
    focus_p95_ms: p95(result.focusLatency),
    runs: result.focusLatency.length,
    requests: result.findRequests.length,
  });
  expect(p95(result.focusLatency)).toBeLessThanOrEqual(16);
});

test('S2 a common term highlights at once and reads one page, the list untouched', async ({
  page,
}) => {
  await open(page);
  const pages: number[] = [];
  const latency: number[] = [];
  for (let run = 0; run < RUNS; run += 1) {
    await page.evaluate(() => window.__find.reset());
    const before = await page.evaluate(() => window.__find.scrollTop());
    await openFind(page);
    await typeTerm(page, 'beacon');
    await expect(count(page)).toHaveText('100+ matches');
    const result = await counters(page);
    pages.push(result.findRequests.filter((r) => r.completed).length);
    latency.push(...result.highlightLatency.slice(0, 1));
    expect(result.listPages).toBe(0);
    expect(result.listRefreshes).toBe(0);
    expect(await page.evaluate(() => window.__find.scrollTop())).toBe(before);
    await page.keyboard.press('Escape');
    // A term read before reuses its pages (S14); each run reads afresh.
    await page.evaluate(() => window.__find.forget());
  }
  metric('S2', {
    highlight_p95_ms: p95(latency),
    page_requests_per_term: [...new Set(pages)],
  });
  expect(pages.every((value) => value === 1)).toBe(true);
  expect(p95(latency)).toBeLessThanOrEqual(50);
});

test('S3 fast typing reads only the last term', async ({ page }) => {
  await open(page);
  await openFind(page);
  const started = Date.now();
  await page.keyboard.type('row 1234', { delay: 75 });
  const typedMs = Date.now() - started;
  await page.waitForTimeout(500);
  const result = await counters(page);
  const completed = result.findRequests.filter((r) => r.completed);
  const superseded = result.findRequests.filter((r) => r.term !== 'row 1234');
  metric('S3', {
    typed_ms: typedMs,
    requests: result.findRequests.length,
    completed: completed.length,
    superseded_aborted: superseded.every((r) => r.aborted),
  });
  expect(completed.map((r) => r.term)).toEqual(['row 1234']);
  expect(superseded.every((r) => r.aborted)).toBe(true);
  await expect(count(page)).toHaveText('11 matches');
});

test('S4 a dense term reads one page and stays small', async ({ page }) => {
  await open(page);
  await openFind(page);
  const heapBefore = await page.evaluate(() => {
    (window as { gc?: () => void }).gc?.();
    return (performance as { memory?: { usedJSHeapSize: number } }).memory
      ?.usedJSHeapSize;
  });
  await typeTerm(page, 'row');
  await expect(count(page)).toHaveText('100+ matches');
  const heapAfter = await page.evaluate(() => {
    (window as { gc?: () => void }).gc?.();
    return (performance as { memory?: { usedJSHeapSize: number } }).memory
      ?.usedJSHeapSize;
  });
  const result = await counters(page);
  const growthMb =
    heapBefore && heapAfter ? (heapAfter - heapBefore) / 1024 / 1024 : 0;
  metric('S4', {
    requests: result.findRequests.length,
    heap_growth_mb: Math.round(growthMb * 100) / 100,
  });
  expect(result.findRequests.length).toBe(1);
  expect(growthMb).toBeLessThanOrEqual(5);
});

test('S5 no matches after one page', async ({ page }) => {
  await open(page);
  await openFind(page);
  await typeTerm(page, 'qqqq');
  await expect(count(page)).toHaveText('No matches');
  const result = await counters(page);
  metric('S5', { requests: result.findRequests.length });
  expect(result.findRequests.length).toBe(1);
  expect(result.listPages).toBe(0);
});

test('S6 stepping through 500 matches reads a page per hundred, ahead of the steps', async ({
  page,
}) => {
  await open(page);
  await openFind(page);
  await typeTerm(page, 'beacon');
  await expect(count(page)).toHaveText('100+ matches');
  const waits: number[] = [];
  for (let step = 1; step <= 500; step += 1) {
    const started = Date.now();
    await page.keyboard.press('Enter');
    await expect(count(page)).toHaveText(new RegExp(`^${step} of `));
    waits.push(Date.now() - started);
  }
  const result = await counters(page);
  const completed = result.findRequests.filter((r) => r.completed).length;
  metric('S6', {
    page_requests: completed,
    step_p95_ms: p95(waits),
    step_max_ms: Math.max(...waits),
    list_pages: result.listPages,
    gap_pages: result.gapPages,
    far_loads_started: result.gapLoadsStarted,
  });
  // Five pages hold the 500 matches. A sixth is read only if the rows the
  // jumps loaded hold fewer than five matches past the 500th by then.
  expect(completed).toBeGreaterThanOrEqual(Math.ceil(500 / 100));
  expect(completed).toBeLessThanOrEqual(Math.ceil(500 / 100) + 1);
  expect(Math.max(...waits)).toBeLessThanOrEqual(300);
  // Each step waits for its match's rows, so a far-row load starts only for
  // a match below the rows loaded so far, not at each of the 500.
  expect(result.gapLoadsStarted).toBeLessThanOrEqual(10);
});

test('holding Enter never names a match that is not on screen', async ({
  page,
}) => {
  // Far rows and pages of matches both take 300 ms; the held key repeats
  // every 25-30 ms. "beacon" rows are 33 apart, so the steps run through
  // loaded rows, wait for gap pages of rows below them, and wait at the end
  // of the first page of 100 matches for the next.
  await open(page, '?latency=300');
  await openFind(page);
  await typeTerm(page, 'beacon');
  await expect(count(page)).toHaveText('100+ matches', { timeout: 5000 });
  const samples: { index: number; key?: string; shown: boolean }[] = [];
  for (let repeat = 0; repeat < 200; repeat += 1) {
    await page.keyboard.down('Enter');
    // The frame after the repeat: what the person sees.
    samples.push(
      await page.evaluate(async () => {
        await new Promise((resolve) => requestAnimationFrame(resolve));
        return window.__find.active();
      })
    );
    await page.waitForTimeout(20);
  }
  await page.keyboard.up('Enter');
  const released = await page.evaluate(() => window.__find.active());
  await page.waitForTimeout(1500);
  const after = await page.evaluate(() => window.__find.active());
  const result = await counters(page);

  // Every change of the active match, as the controller made it.
  const changes = result.active
    .map((entry) => entry.index)
    .filter((index, i, all) => index > 0 && index !== all[i - 1]);
  const moves = changes.slice(1).map((index, i) => index - (changes[i] ?? 0));
  const hidden = samples.filter((sample) => sample.index > 0 && !sample.shown);
  metric('hold-enter', {
    repeats: 200,
    reached: released.index,
    moves: changes.length,
    largest_move: Math.max(...moves),
    samples_naming_a_match_off_screen: hidden.length,
    moved_after_keyup: after.index !== released.index,
    far_loads_started: result.gapLoadsStarted,
    far_loads_at_once: result.gapLoadsMax,
    page_requests: result.findRequests.filter((r) => r.completed).length,
  });
  // After every repeat the count names the match on screen, and each move is
  // one match on.
  expect(hidden).toEqual([]);
  expect(moves.every((move) => move === 1)).toBe(true);
  expect(after).toEqual(released);
  expect(result.gapLoadsMax).toBe(1);
});

test('S7 stepping back from the first match wraps to the last known one', async ({
  page,
}) => {
  await open(page);
  await openFind(page);
  await typeTerm(page, 'delta');
  await expect(count(page)).toHaveText('100+ matches');
  await page.keyboard.press('Enter');
  await expect(count(page)).toHaveText('1 of 100+');
  const before = (await counters(page)).findRequests.length;
  await page.keyboard.press('Shift+Enter');
  await expect(count(page)).toHaveText(/^100 of /);
  const result = await counters(page);
  metric('S7', {
    requests_before: before,
    requests_after: result.findRequests.length,
  });
  // The list pages only downward: the wrap lands on the last known match,
  // within five of the end, which asks for the next page.
  expect(result.findRequests.length).toBe(before + 1);
});

test('S8 a single match far below the loaded rows is found and reached', async ({
  page,
}) => {
  const reach: number[] = [];
  let gapPages = 0;
  for (let run = 0; run < RUNS; run += 1) {
    await open(page);
    await openFind(page);
    await typeTerm(page, 'unicorn');
    await expect(count(page)).toHaveText('1 match');
    const found = await counters(page);
    expect(found.findRequests.length).toBe(1);
    const started = Date.now();
    await page.keyboard.press('Enter');
    await expect(page.getByText('Row 60000 unicorn')).toBeVisible();
    await expect(count(page)).toHaveText('1 of 1');
    reach.push(Date.now() - started);
    gapPages = (await counters(page)).gapPages;
  }
  metric('S8', {
    reach_p95_ms: p95(reach),
    gap_pages: gapPages,
    find_requests: 1,
  });
  expect(p95(reach)).toBeLessThanOrEqual(3000);
});

test('S8 Escape cancels the jump down to a far match', async ({ page }) => {
  await open(page, '?latency=200');
  await openFind(page);
  await typeTerm(page, 'unicorn');
  await expect(count(page)).toHaveText('1 match');
  await page.keyboard.press('Enter');
  await expect(count(page)).toHaveText(/^Loading/);
  await page.keyboard.press('Escape');
  const rows = await page.evaluate(() => window.__find.rowCount());
  await page.waitForTimeout(600);
  const after = await page.evaluate(() => window.__find.rowCount());
  metric('S8-escape', { rows_at_escape: rows, rows_after: after });
  expect(after).toBe(rows);
  await expect(page.getByRole('grid', { name: 'Rows' })).toBeFocused();
});

test('S9 paging to the end makes the count exact and reads nothing more', async ({
  page,
}) => {
  await open(page);
  await openFind(page);
  await typeTerm(page, 'delta');
  await expect(count(page)).toHaveText('100+ matches');
  for (let step = 1; step <= 143; step += 1) {
    await page.keyboard.press('Enter');
    await expect(count(page)).toHaveText(new RegExp(`^${step} of `));
  }
  await expect(count(page)).toHaveText('143 of 143');
  const requests = (await counters(page)).findRequests.length;
  for (let step = 1; step <= 10; step += 1) {
    await page.keyboard.press('Enter');
    await expect(count(page)).toHaveText(new RegExp(`^${step} of `));
  }
  const result = await counters(page);
  metric('S9', { requests, after_more_steps: result.findRequests.length });
  expect(result.findRequests.length).toBe(requests);
});

test('S10 a row written while find is open updates the count, the list left alone', async ({
  page,
}) => {
  await open(page);
  await openFind(page);
  await typeTerm(page, 'zephyr');
  await expect(count(page)).toHaveText('10 matches');
  const before = await counters(page);
  const scroll = await page.evaluate(() => window.__find.scrollTop());
  await page.evaluate(() => window.__find.insertRow('Fresh zephyr note'));
  await expect(count(page)).toHaveText('11 matches');
  const result = await counters(page);
  metric('S10', { count_before: 10, count_after: 11 });
  expect(result.findRequests.length).toBe(before.findRequests.length);
  expect(result.listPages).toBe(before.listPages);
  expect(await page.evaluate(() => window.__find.scrollTop())).toBe(scroll);
});

test('S11 Escape aborts the page in flight and gives the list the focus', async ({
  page,
}) => {
  await open(page, '?latency=1000');
  await openFind(page);
  await page.keyboard.type('beacon');
  await page.waitForTimeout(300);
  await page.keyboard.press('Escape');
  await page.waitForTimeout(1200);
  const result = await counters(page);
  const highlights = await page.evaluate(
    () => CSS.highlights.get('list-find')?.size ?? 0
  );
  metric('S11', {
    requests: result.findRequests.length,
    aborted: result.findRequests.filter((r) => r.aborted).length,
    highlights_after: highlights,
  });
  expect(result.findRequests.map((r) => r.aborted)).toEqual([true]);
  expect(highlights).toBe(0);
  await expect(page.getByRole('grid', { name: 'Rows' })).toBeFocused();
});

test('S14 opening again on the same term reuses its pages', async ({
  page,
}) => {
  await open(page);
  await openFind(page);
  await typeTerm(page, 'beacon');
  await expect(count(page)).toHaveText('100+ matches');
  await page.keyboard.press('Escape');
  const before = await counters(page);
  await openFind(page);
  await typeTerm(page, 'beacon');
  await expect(count(page)).toHaveText('100+ matches');
  const result = await counters(page);
  metric('S14', {
    requests_first: before.findRequests.length,
    requests_reopened: result.findRequests.length,
  });
  expect(result.findRequests.length).toBe(before.findRequests.length);
  expect(result.listPages).toBe(0);
});
