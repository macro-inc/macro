import { appendFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { expect, type Page, test } from '@playwright/test';
import {
  CHANNEL_ID,
  MEMBERS,
  newerMessageId,
  SEARCH_PAGE,
  searchLeg,
  searchPage,
  threadOf,
  timelinePage,
} from './synthetic-channel';

/**
 * Budgets are soft expectations: a missed one fails the run but lets the
 * other scenarios record their numbers.
 *
 * Find in a channel over dataset D2 (200,000 messages, `synthetic-channel.ts`),
 * scenarios S1-S12 and S14 of `~/plans/cmd-f-search/TEST-PLAN.md`. Every
 * request the channel makes is answered here and counted; each scenario
 * records its numbers to `find-metrics.jsonl` beside this file (ignored).
 */

const PATH = '/src/features/channel/Channel/find-browser-test/find.html';
const RUNS = Number(process.env.CHANNEL_FIND_RUNS ?? 20);
// Beside the output folder, which Playwright empties at the start of a run.
const METRICS = fileURLToPath(new URL('./find-metrics.jsonl', import.meta.url));

type Logged = {
  kind: 'search' | 'timeline' | 'thread';
  leg?: 'words' | 'senders' | 'mentions';
  query?: string;
  cursor?: string | null;
  around?: string | null;
  startedAt: number;
  finishedAt?: number;
  aborted?: boolean;
};

type Latency = { search: number; timeline: number; slowSearch: number };

function record(scenario: string, numbers: Record<string, unknown>) {
  appendFileSync(METRICS, `${JSON.stringify({ scenario, ...numbers })}\n`);
  console.log(scenario, JSON.stringify(numbers));
}

const p95 = (samples: number[]) => {
  if (samples.length === 0) return 0;
  const sorted = [...samples].sort((a, b) => a - b);
  return sorted[
    Math.min(sorted.length - 1, Math.ceil(sorted.length * 0.95) - 1)
  ];
};
const round = (n: number) => Math.round(n * 10) / 10;

/**
 * The steps that crossed into a page of matches read on the way: step `i`
 * lands on match `i + first`.
 */
const boundaryWaits = (steps: { ms: number }[], first = 1) =>
  steps
    .filter((_, i) => i + first > 1 && (i + first) % SEARCH_PAGE === 1)
    .map((s) => s.ms);

const stalls = (steps: { ms: number; count?: string }[]) =>
  steps.filter((s) => Number.isNaN(s.ms)).map((s) => s.count);

async function openChannel(page: Page, latency: Partial<Latency> = {}) {
  const delays: Latency = {
    search: 120,
    timeline: 80,
    slowSearch: 3000,
    ...latency,
  };
  const log: Logged[] = [];
  const entries = new Map<object, Logged>();
  page.on('requestfailed', (request) => {
    const entry = entries.get(request);
    if (entry) entry.aborted = true;
  });
  await page.route('**/*', async (route) => {
    const request = route.request();
    const url = new URL(request.url());
    const answer = async (
      entry: Logged,
      delay: number,
      body: () => unknown
    ) => {
      log.push(entry);
      entries.set(request, entry);
      await new Promise((resolve) => setTimeout(resolve, delay));
      if (entry.aborted) return;
      try {
        await route.fulfill({ json: body() });
        entry.finishedAt = Date.now();
      } catch {
        entry.aborted = true;
      }
    };
    if (url.pathname.endsWith('/search/channel')) {
      const body = request.postDataJSON();
      const cursor = url.searchParams.get('cursor');
      const slow = (body.query ?? '').includes('slowterm');
      await answer(
        {
          kind: 'search',
          leg: searchLeg(body),
          query: body.query ?? '',
          cursor,
          startedAt: Date.now(),
        },
        slow ? delays.slowSearch : delays.search,
        () => searchPage(body, cursor)
      );
    } else if (
      url.pathname.endsWith('/timeline') &&
      url.pathname.includes(CHANNEL_ID)
    ) {
      const selection = JSON.parse(url.searchParams.get('selection') ?? '{}');
      await answer(
        {
          kind: 'timeline',
          around: selection.around ?? null,
          cursor: selection.cursor?.id ?? null,
          startedAt: Date.now(),
        },
        delays.timeline,
        () => timelinePage(selection)
      );
    } else if (url.pathname.includes(`${CHANNEL_ID}/threads/`)) {
      const id = decodeURIComponent(url.pathname.split('/threads/')[1] ?? '');
      await answer(
        { kind: 'thread', startedAt: Date.now() },
        delays.timeline,
        () => threadOf(id)
      );
    } else if (
      url.hostname === 'localhost' &&
      !url.pathname.startsWith('/__macro_dev/')
    ) {
      await route.continue();
    } else {
      // Nothing else is read; no hosted data is ever reached.
      await route.fulfill({ status: 404, json: {} });
    }
  });
  await page.routeWebSocket('**/*', (socket) => socket.close());
  await page.goto(PATH);
  await page
    .locator('[data-message-id]')
    .first()
    .waitFor({ state: 'attached', timeout: 240_000 });
  await installProbe(page);
  return log;
}

/** Times key presses against what the find bar and the highlights show. */
async function installProbe(page: Page) {
  await page.evaluate(() => {
    const probe = {
      lastKey: 0,
      opened: null as number | null,
      settledTerm: '',
      termShown: null as number | null,
    };
    Object.assign(window, { findProbe: probe });
    // On the window, so it runs before the app's own capturing key handler.
    window.addEventListener(
      'keydown',
      () => {
        probe.lastKey = performance.now();
        probe.opened = null;
        probe.termShown = null;
      },
      true
    );
    document.addEventListener(
      'focusin',
      (event) => {
        if (
          probe.opened === null &&
          event.target instanceof Element &&
          event.target.closest('[data-find-bar]')
        )
          probe.opened = performance.now() - probe.lastKey;
      },
      true
    );
    const loop = () => {
      const highlight = CSS.highlights.get('find-match');
      const active = CSS.highlights.get('find-match-active');
      const ranges = [...(highlight ?? []), ...(active ?? [])];
      if (
        probe.termShown === null &&
        probe.settledTerm &&
        ranges.length > 0 &&
        ranges.every(
          (range) => range.toString().toLowerCase() === probe.settledTerm
        )
      )
        probe.termShown = performance.now() - probe.lastKey;
      requestAnimationFrame(loop);
    };
    requestAnimationFrame(loop);
  });
}

/** What the rendered-text index holds and has spent (development builds). */
const indexStats = (page: Page) =>
  page.evaluate(() => {
    const raw = document.querySelector<HTMLElement>(
      '[data-channel-message-list]'
    )?.dataset.findIndex;
    return raw
      ? (JSON.parse(raw) as { rows: number; chars: number; readMs: number })
      : null;
  });

const scrollTop = (page: Page) =>
  page.evaluate(
    () => document.querySelector('[data-channel-scroll]')?.scrollTop ?? -1
  );

const countText = (page: Page) =>
  page.evaluate(
    () => document.querySelector('[data-find-count]')?.textContent?.trim() ?? ''
  );

const highlightTexts = (page: Page) =>
  page.evaluate(() => {
    const ranges = [
      ...(CSS.highlights.get('find-match') ?? []),
      ...(CSS.highlights.get('find-match-active') ?? []),
    ];
    return ranges.map((range) => range.toString().toLowerCase());
  });

async function focusList(page: Page) {
  await page.evaluate(() =>
    document
      .querySelector<HTMLElement>('[data-channel-message-list]')
      ?.focus({ preventScroll: true })
  );
}

async function openFind(page: Page) {
  await focusList(page);
  await page.keyboard.press('Control+f');
  await page
    .locator('[data-find-bar] [contenteditable="true"]')
    .waitFor({ state: 'visible' });
}

async function typeTerm(page: Page, term: string, delay = 40) {
  await page.evaluate((t) => {
    (
      window as unknown as { findProbe: { settledTerm: string } }
    ).findProbe.settledTerm = t;
  }, term);
  await page.keyboard.type(term, { delay });
}

async function closeFind(page: Page) {
  // A first Escape may only close the field's suggestions. A closed bar
  // stays mounted, hidden.
  const bar = page.locator('[data-find-bar]');
  for (let i = 0; i < 3; i++) {
    if (!(await bar.isVisible())) return;
    await page.keyboard.press('Escape');
    await page.waitForTimeout(50);
  }
  await expect(bar).toBeHidden();
}

const searches = (log: Logged[], since = 0) =>
  log.slice(since).filter((entry) => entry.kind === 'search');
const timelines = (log: Logged[], since = 0) =>
  log.slice(since).filter((entry) => entry.kind === 'timeline');

/**
 * Presses `key` and waits for the step's match to be drawn as the active one,
 * returning how long that took from the key press, and the count after it.
 */
async function step(page: Page, key: string) {
  const before = await countText(page);
  await page.keyboard.press(key);
  return page.evaluate(async (previous) => {
    const probe = (window as unknown as { findProbe: { lastKey: number } })
      .findProbe;
    for (;;) {
      await new Promise(requestAnimationFrame);
      const count = document.querySelector('[data-find-count]');
      const moved = (count?.textContent ?? '') !== previous;
      // The spinner keeps its room, hidden, when nothing loads.
      const loading = !!count?.querySelector(
        ':scope > :not(.invisible) [aria-hidden="true"]'
      );
      const active = CSS.highlights.get('find-match-active')?.size ?? 0;
      const elapsed = performance.now() - probe.lastKey;
      if (moved && !loading && active > 0)
        return { ms: elapsed, count: count?.textContent?.trim() };
      if (elapsed > 10_000)
        return {
          ms: Number.NaN,
          count: `${count?.textContent?.trim()} (stalled: moved ${moved}, loading ${loading}, active ${active})`,
        };
    }
  }, before);
}

test('S1 open, S2 typing a common term, S3 typing fast and S5 no matches', async ({
  page,
}) => {
  const log = await openChannel(page);
  const opens: number[] = [];
  const highlights: number[] = [];
  const settledRequests: number[] = [];
  const fastRequests: number[] = [];
  const noMatchRequests: number[] = [];
  for (let run = 0; run < RUNS; run++) {
    // S1: the bar opens, focused, with no request.
    const before = log.length;
    await openFind(page);
    const opened = await page.evaluate(
      () =>
        (window as unknown as { findProbe: { opened: number } }).findProbe
          .opened
    );
    opens.push(opened);
    expect(log.length).toBe(before);

    // S2: a common term highlights what is on screen and asks once.
    const top = await scrollTop(page);
    const term = `common${run % 33}`;
    await typeTerm(page, term);
    await page.waitForTimeout(700);
    const shown = await page.evaluate(
      () =>
        (window as unknown as { findProbe: { termShown: number } }).findProbe
          .termShown
    );
    highlights.push(shown);
    const asked = searches(log, before).filter((s) => s.query === term);
    settledRequests.push(searches(log, before).length);
    expect(asked).toHaveLength(1);
    expect(asked[0].cursor).toBeNull();
    expect(timelines(log, before)).toHaveLength(0);
    expect(await scrollTop(page)).toBe(top);
    await closeFind(page);

    // S3: eight keystrokes in 600 ms ask for the last term only.
    const fastStart = log.length;
    await openFind(page);
    await page.keyboard.press('Control+a');
    const fast = `burst${String(run).padStart(3, '0')}`;
    await typeTerm(page, fast, 75);
    await page.waitForTimeout(900);
    const fastSearches = searches(log, fastStart);
    fastRequests.push(fastSearches.filter((s) => !s.aborted).length);
    expect(fastSearches.filter((s) => !s.aborted)).toHaveLength(1);
    expect(fastSearches.filter((s) => !s.aborted)[0].query).toBe(fast);
    const texts = await highlightTexts(page);
    expect(texts.every((text) => text === fast)).toBe(true);
    await closeFind(page);

    // S5: a term nothing has says so after one request.
    const noneStart = log.length;
    await openFind(page);
    await page.keyboard.press('Control+a');
    await typeTerm(page, `zzzz${run}`);
    await expect(page.locator('[data-find-count]')).toHaveText('No matches');
    await page.waitForTimeout(300);
    noMatchRequests.push(searches(log, noneStart).length);
    expect(searches(log, noneStart)).toHaveLength(1);
    await closeFind(page);
  }
  record('S1', { runs: RUNS, openMsP95: round(p95(opens)), budgetMs: 16 });
  record('S2', {
    runs: RUNS,
    renderedTextIndex: await indexStats(page),
    keystrokeToHighlightMsP95: round(p95(highlights)),
    budgetMs: 50,
    pageRequestsPerTerm: [...new Set(settledRequests)],
    timelineRequestsWhileTyping: 0,
    scrollMoved: false,
  });
  record('S3', {
    runs: RUNS,
    completedRequestsPerBurst: [...new Set(fastRequests)],
  });
  record('S5', {
    runs: RUNS,
    requestsPerTerm: [...new Set(noMatchRequests)],
  });
  expect.soft(p95(opens)).toBeLessThanOrEqual(16);
  expect.soft(p95(highlights)).toBeLessThanOrEqual(50);
});

test('S4 a dense term reads one page and holds little memory', async ({
  page,
}) => {
  const log = await openChannel(page);
  const growth: number[] = [];
  const counts: string[] = [];
  for (let run = 0; run < 1; run++) {
    const heap = () =>
      page.evaluate(() => {
        (window as unknown as { gc?: () => void }).gc?.();
        return (
          (performance as unknown as { memory: { usedJSHeapSize: number } })
            .memory.usedJSHeapSize ?? 0
        );
      });
    const before = await heap();
    const start = log.length;
    await openFind(page);
    await page.keyboard.press('Control+a');
    await typeTerm(page, 'alpha');
    await page.waitForTimeout(800);
    counts.push(await countText(page));
    expect(searches(log, start)).toHaveLength(1);
    growth.push((await heap()) - before);
    await closeFind(page);
  }
  record('S4', {
    runs: growth.length,
    count: [...new Set(counts)],
    pagesBeforeAStep: 1,
    heapGrowthMbP95: round(p95(growth) / 1024 / 1024),
    budgetMb: 5,
  });
  expect.soft(p95(growth)).toBeLessThanOrEqual(5 * 1024 * 1024);
});

test('S6 stepping forward through 500 matches pages one at a time', async ({
  page,
}) => {
  // Five hundred steps, most of them loading a window.
  test.setTimeout(2_400_000);
  const log = await openChannel(page);
  await openFind(page);
  await typeTerm(page, 'beta');
  await page.waitForTimeout(800);
  const start = log.length;
  const steps: { ms: number; count?: string }[] = [];
  let inFlightMax = 0;
  const total = Number(process.env.CHANNEL_FIND_S6_STEPS ?? 500);
  const slow: { at?: string; ms: number; searchesSoFar: number }[] = [];
  for (let i = 0; i < total; i++) {
    const taken = await step(page, 'Enter');
    steps.push(taken);
    if (taken.ms > 300)
      slow.push({
        at: taken.count,
        ms: round(taken.ms),
        searchesSoFar: searches(log, start).length,
      });
    const open = searches(log).filter(
      (entry) => !entry.finishedAt && !entry.aborted
    ).length;
    inFlightMax = Math.max(inFlightMax, open);
  }
  const pages = searches(log, start);
  const firstAndPaged = 1 + pages.length;
  const waits = steps.map((s) => s.ms).filter((ms) => !Number.isNaN(ms));
  const atBoundary = boundaryWaits(steps);
  record('S6', {
    steps: total,
    pageRequests: firstAndPaged,
    expected: Math.ceil(500 / SEARCH_PAGE),
    maxPagesInFlight: inFlightMax,
    boundaryStepWaitMsP95: round(p95(atBoundary)),
    boundaryStepWaitMsMax: round(Math.max(0, ...atBoundary)),
    budgetMs: 300,
    stepWaitMsP95: round(p95(waits)),
    windowsLoaded: timelines(log, start).length,
    renderedTextIndex: await indexStats(page),
    stepsOver300Ms: slow.length,
    slowestSteps: [...slow].sort((a, b) => b.ms - a.ms).slice(0, 8),
    stalls: stalls(steps),
  });
  expect.soft(Math.max(0, ...atBoundary)).toBeLessThanOrEqual(300);
  expect(stalls(steps)).toEqual([]);
  expect(inFlightMax).toBeLessThanOrEqual(1);
  expect(firstAndPaged).toBeLessThanOrEqual(Math.ceil(500 / SEARCH_PAGE) + 1);
});

test('S7 stepping older with Up pages the same way and wraps only when done', async ({
  page,
}) => {
  const log = await openChannel(page);
  await openFind(page);
  await typeTerm(page, 'delta');
  await page.waitForTimeout(800);
  // Newer than the first match pages nothing and wraps nowhere yet.
  await step(page, 'Enter');
  const atFirst = await countText(page);
  await page.keyboard.press('Shift+Enter');
  await page.waitForTimeout(200);
  expect(await countText(page)).toBe(atFirst);
  const start = log.length;
  const steps: { ms: number; count?: string }[] = [];
  for (let i = 0; i < 120; i++) steps.push(await step(page, 'ArrowUp'));
  const atBoundary = boundaryWaits(steps, 2);
  // The first page was read by typing; the steps read the rest.
  const pageRequests = 1 + searches(log, start).length;
  record('S7', {
    steps: 120,
    pageRequests,
    expected: Math.ceil(121 / SEARCH_PAGE),
    boundaryStepWaitMsMax: round(Math.max(0, ...atBoundary)),
    budgetMs: 300,
    stepWaitMsP95: round(p95(steps.map((s) => s.ms))),
    wrappedBeforeExhausted: false,
    stalls: stalls(steps),
  });
  expect(pageRequests).toBeLessThanOrEqual(Math.ceil(121 / SEARCH_PAGE) + 1);
  expect.soft(Math.max(0, ...atBoundary)).toBeLessThanOrEqual(300);
  expect(stalls(steps)).toEqual([]);
});

test('S8 a single match six months back: one page, one window, Escape stops it', async ({
  page,
  browser,
}) => {
  const log = await openChannel(page);
  const reaches: number[] = [];
  const pageCounts: number[] = [];
  const windows: number[] = [];
  for (let run = 0; run < RUNS; run++) {
    const start = log.length;
    await openFind(page);
    await page.keyboard.press('Control+a');
    await typeTerm(page, 'omega');
    await expect(page.locator('[data-find-count]')).toHaveText('1');
    pageCounts.push(searches(log, start).length);
    const { ms, count } = await step(page, 'Enter');
    expect(count).toBe('1 of 1');
    reaches.push(ms);
    // One window around it, or none when an earlier run left it cached.
    windows.push(timelines(log, start).filter((t) => t.around).length);
    expect(windows.at(-1)).toBeLessThanOrEqual(1);
    await closeFind(page);
    // Back to the latest messages for the next run.
    await focusList(page);
    await page.keyboard.press('Shift+G');
    await page.waitForTimeout(400);
  }
  // Escape while the window loads: it stops, and the view stays put.
  const slowPage = await browser.newPage();
  const slow = await openChannel(slowPage, { timeline: 3000 });
  await openFind(slowPage);
  await typeTerm(slowPage, 'omega');
  await expect(slowPage.locator('[data-find-count]')).toHaveText('1');
  const firstRow = await slowPage
    .locator('[data-message-id]')
    .first()
    .getAttribute('data-message-id');
  await slowPage.keyboard.press('Enter');
  // The bar shows the window loading; the channel has not moved.
  await expect(
    slowPage
      .locator('[data-find-count] > :not(.invisible) [aria-hidden="true"]')
      .first()
  ).toBeVisible({ timeout: 2000 });
  await slowPage.keyboard.press('Escape');
  await slowPage.waitForTimeout(3500);
  expect(
    await slowPage
      .locator('[data-message-id]')
      .first()
      .getAttribute('data-message-id')
  ).toBe(firstRow);
  await slowPage.close();
  record('S8', {
    runs: RUNS,
    pageRequests: [...new Set(pageCounts)],
    windowsPerJump: [...new Set(windows)],
    enterToMatchMsP95: round(p95(reaches)),
    budgetMs: 500,
    progressInFindBar: true,
    escapeKeptView: true,
    windowsRequestedOnEscape: timelines(slow).filter((t) => t.around).length,
  });
  expect.soft(p95(reaches)).toBeLessThanOrEqual(500);
});

test('S9 exhausting paging makes no more requests', async ({ page }) => {
  const log = await openChannel(page);
  await openFind(page);
  await typeTerm(page, 'delta');
  await page.waitForTimeout(800);
  const total = await countText(page);
  const steps: { ms: number; count?: string }[] = [];
  for (let i = 0; i < 200; i++) steps.push(await step(page, 'Enter'));
  const exhausted = searches(log).length;
  for (let i = 0; i < 20; i++) steps.push(await step(page, 'Enter'));
  record('S9', {
    count: total,
    pageRequests: exhausted,
    requestsAfterExhausted: searches(log).length - exhausted,
    finalCount: await countText(page),
    stalls: stalls(steps),
  });
  expect(stalls(steps)).toEqual([]);
  expect(total).toBe('200');
  expect(searches(log).length).toBe(exhausted);
  expect(exhausted).toBe(200 / SEARCH_PAGE);
});

test('S10 a new message while find is open updates the count, not the view', async ({
  page,
}) => {
  const log = await openChannel(page);
  await page.evaluate(() => {
    const scroller = document.querySelector('[data-channel-scroll]');
    if (scroller) scroller.scrollTop -= 400;
  });
  await page.waitForTimeout(300);
  await openFind(page);
  await typeTerm(page, 'beta');
  await page.waitForTimeout(800);
  const before = await countText(page);
  const top = await scrollTop(page);
  const start = log.length;
  const created = new Date(Date.parse('2026-12-04T12:01:00Z')).toISOString();
  await page.evaluate(
    ({ id, created, sender, channel }) =>
      window.findFixture.insertMessage({
        id,
        parent: { type: 'channel', id: channel },
        thread_id: null,
        kind: 'message',
        sender_id: sender,
        mentions: [],
        content: 'beta arrived live',
        created_at: created,
        updated_at: created,
        attachments: [],
        reactions: [],
        state: {
          root_id: id,
          user_id: sender,
          resolved: false,
          anchor: null,
          created_at: created,
          updated_at: created,
        },
        thread: { reply_count: 0, latest_reply_at: null, preview: [] },
      } as never),
    {
      id: newerMessageId(60),
      created,
      sender: MEMBERS[2],
      channel: CHANNEL_ID,
    }
  );
  await page.waitForTimeout(400);
  const after = await countText(page);
  record('S10', {
    countBefore: before,
    countAfter: after,
    timelineRequests: timelines(log, start).length,
    searchRequests: searches(log, start).length,
    scrollMoved: (await scrollTop(page)) !== top,
  });
  expect(Number(after)).toBe(Number(before) + 1);
  expect(timelines(log, start)).toHaveLength(0);
  expect(await scrollTop(page)).toBe(top);
});

test('S11 Escape while a page is in flight aborts it', async ({ page }) => {
  const log = await openChannel(page);
  let aborted = 0;
  const runs = Math.min(RUNS, 5);
  for (let run = 0; run < runs; run++) {
    const start = log.length;
    await openFind(page);
    await page.keyboard.press('Control+a');
    await typeTerm(page, `slowterm`);
    await expect
      .poll(() => searches(log, start).length, { timeout: 2000 })
      .toBe(1);
    await page.keyboard.press('Escape');
    await page.waitForTimeout(3500);
    const request = searches(log, start)[0];
    if (request.aborted) aborted += 1;
    expect(await highlightTexts(page)).toEqual([]);
    expect(
      await page.evaluate(
        () =>
          document.activeElement?.hasAttribute('data-channel-message-list') ??
          false
      )
    ).toBe(true);
  }
  record('S11', { runs, abortedRequests: aborted, highlightsAfter: 0 });
  expect(aborted).toBe(runs);
});

test('S12 names and mentions: each search the term starts pages on steps', async ({
  page,
}) => {
  const log = await openChannel(page);
  await openFind(page);
  const start = log.length;
  await typeTerm(page, 'grace');
  await page.waitForTimeout(900);
  const legs = searches(log, start).map((entry) => entry.leg);
  const ranges = await page.evaluate(() =>
    [
      ...(CSS.highlights.get('find-match') ?? []),
      ...(CSS.highlights.get('find-match-active') ?? []),
    ].map((range) => {
      // Outside the body, a message's own text is its header: the name.
      const element = range.startContainer.parentElement;
      if (element?.closest('[data-message-content]')) return 'body';
      return element?.closest('[data-message-id]') ? 'sender' : 'other';
    })
  );
  const stepStart = log.length;
  let inFlightMax = 0;
  for (let i = 0; i < 120; i++) {
    await step(page, 'Enter');
    inFlightMax = Math.max(
      inFlightMax,
      searches(log).filter((entry) => !entry.finishedAt && !entry.aborted)
        .length
    );
  }
  const paged = searches(log, stepStart);
  await page.keyboard.press('Control+a');
  const roadmapStart = log.length;
  await typeTerm(page, 'roadmap');
  await page.waitForTimeout(900);
  const roadmapRanges = await highlightTexts(page);
  record('S12', {
    firstPageLegs: legs,
    highlightedIn: [...new Set(ranges)],
    pageRequestsOnSteps: paged.map((entry) => entry.leg),
    maxPagesInFlight: inFlightMax,
    roadmapRequests: searches(log, roadmapStart).length,
    // The fixture serves no previews, so the document's chip shows it
    // unavailable rather than its title: the match comes from its Markdown.
    roadmapHighlights: roadmapRanges.length,
    roadmapCount: await countText(page),
  });
  expect(legs.sort()).toEqual(['mentions', 'senders', 'words']);
  expect(ranges).toContain('sender');
  expect(ranges).toContain('body');
  expect(inFlightMax).toBeLessThanOrEqual(1);
  expect(Number(await countText(page))).toBeGreaterThan(0);
});

test('S14 reopening find on the same term reuses its pages', async ({
  page,
}) => {
  const log = await openChannel(page);
  let refetched = 0;
  for (let run = 0; run < RUNS; run++) {
    // Two digits: `common1` would also match `common10` to `common19`.
    const term = `common${10 + (run % 23)}`;
    await openFind(page);
    await page.keyboard.press('Control+a');
    await typeTerm(page, term);
    // Once the search has answered, the count is exact.
    await expect
      .poll(() => countText(page), { timeout: 5000 })
      .toMatch(/^\d+$/);
    const count = await countText(page);
    await closeFind(page);
    const start = log.length;
    await openFind(page);
    await page.waitForTimeout(700);
    if (searches(log, start).length > 0 || timelines(log, start).length > 0)
      refetched += 1;
    expect(await countText(page)).toBe(count);
    await closeFind(page);
  }
  record('S14', { runs: RUNS, reopensThatRefetched: refetched });
  expect(refetched).toBe(0);
});

test('S15 what rows render, such as their times, is found in loaded messages', async ({
  page,
}) => {
  const log = await openChannel(page);
  // A time a row shows, as the channel renders it in this browser's zone.
  const time = await page.evaluate(() =>
    document.querySelector('[data-message-id] time')?.textContent?.trim()
  );
  expect(time).toBeTruthy();
  const term = (time ?? '').split(' ')[0];
  const start = log.length;
  await openFind(page);
  await typeTerm(page, term);
  await page.waitForTimeout(900);
  const shown = await page.evaluate(() => {
    const ranges = [
      ...(CSS.highlights.get('find-match') ?? []),
      ...(CSS.highlights.get('find-match-active') ?? []),
    ];
    return {
      ranges: ranges.length,
      inTime: ranges.filter((range) =>
        range.startContainer.parentElement?.closest('time')
      ).length,
      note: [...document.querySelectorAll('[data-find-bar] span')]
        .map((span) => span.textContent ?? '')
        .find((text) => text.includes('loaded messages')),
    };
  });
  record('S15', {
    term,
    count: await countText(page),
    highlights: shown.ranges,
    highlightsInTimes: shown.inTime,
    note: shown.note ?? null,
    searchRequests: searches(log, start).length,
    renderedTextIndex: await indexStats(page),
  });
  expect(shown.inTime).toBeGreaterThan(0);
  expect(shown.note).toBeTruthy();
});

test('S16 a held Enter never names a match the channel isn’t showing', async ({
  page,
}) => {
  // Window loads (300 ms) and pages (1.5 s) slower than a held key repeats.
  const log = await openChannel(page, { search: 1500, timeline: 300 });
  await openFind(page);
  await typeTerm(page, 'alpha');
  await expect.poll(() => countText(page), { timeout: 10_000 }).toMatch(/\+$/);
  /** The count, whether a match is still being revealed, and where the
   * active match is drawn: in the list's view or not. */
  const sample = () =>
    page.evaluate(() => {
      const count = document.querySelector('[data-find-count]');
      const at = Number((count?.textContent ?? '').split(' of ')[0]) || 0;
      const revealing = !!count?.querySelector(
        ':scope > :not(.invisible) [aria-hidden]'
      );
      const list = document.querySelector('[data-channel-message-list]');
      const active = [...(CSS.highlights.get('find-match-active') ?? [])];
      const row =
        active[0]?.startContainer.parentElement?.closest('[data-message-id]');
      let inView = false;
      if (row && list) {
        const r = row.getBoundingClientRect();
        const v = list.getBoundingClientRect();
        inView =
          r.bottom > Math.max(v.top, 0) &&
          r.top < Math.min(v.bottom, window.innerHeight);
      }
      return { at, revealing, inView };
    });
  const samples: Awaited<ReturnType<typeof sample>>[] = [];
  // Every change of the count, as it happens: the steps between samples.
  await page.evaluate(() => {
    const count = document.querySelector('[data-find-count]');
    const seen: number[] = [];
    (window as unknown as { countSeen: number[] }).countSeen = seen;
    if (count)
      new MutationObserver(() =>
        seen.push(Number((count.textContent ?? '').split(' of ')[0]) || 0)
      ).observe(count, { childList: true, subtree: true, characterData: true });
  });
  const holdStart = log.length;
  const started = Date.now();
  await page.keyboard.down('Enter');
  while (Date.now() - started < 8000) {
    // A held key: Playwright sends each further press as a repeat.
    await page.waitForTimeout(25);
    await page.keyboard.down('Enter');
    samples.push(await sample());
  }
  await page.keyboard.up('Enter');
  const atRelease = (await sample()).at;
  await page.waitForTimeout(3000);
  const after = await sample();
  // The last match shown with no reveal in flight, as the key went.
  let lastShown = 0;
  let aheadOfShown = 0;
  let notInView = 0;
  const seen = await page.evaluate(
    () => (window as unknown as { countSeen: number[] }).countSeen
  );
  let maxJump = 0;
  for (let i = 1; i < seen.length; i++)
    if (seen[i] !== seen[i - 1])
      maxJump = Math.max(maxJump, seen[i] - seen[i - 1]);
  for (let i = 0; i < samples.length; i++) {
    const s = samples[i];
    if (!s.revealing) {
      if (!s.inView) notInView++;
      lastShown = s.at;
    }
    // While one is revealed the count names it, one past the last shown.
    if (s.at > lastShown + (s.revealing ? 1 : 0)) aheadOfShown++;
  }
  record('S16', {
    heldMs: 8000,
    repeatsSent: samples.length,
    reached: atRelease,
    revealingSamples: samples.filter((s) => s.revealing).length,
    shownSamplesNotInView: notInView,
    samplesAheadOfShown: aheadOfShown,
    maxJumpBetweenCountChanges: maxJump,
    movedAfterRelease: after.at - atRelease,
    shownAfterRelease: after.inView && !after.revealing,
    pagesRead: searches(log).length,
    windowsLoadedWhileHeld: timelines(log, holdStart).length,
  });
  expect(notInView).toBe(0);
  expect(aheadOfShown).toBe(0);
  expect(maxJump).toBeLessThanOrEqual(1);
  expect(after.at).toBe(atRelease);
  expect(after.inView).toBe(true);
  expect(atRelease).toBeGreaterThan(5);
});

test('S17 holding Enter scrolls steadily through a dense term at realistic latency', async ({
  page,
}) => {
  test.setTimeout(180_000);
  // About 150 ms for every timeline page and search page; `beta` sits in
  // every 33rd message, so a few matches fall in each 100-message page.
  const log = await openChannel(page, { search: 150, timeline: 150 });
  await openFind(page);
  await typeTerm(page, 'beta');
  // The search's first page is in: the hold starts from 50 matches known.
  await expect
    .poll(async () => Number.parseInt(await countText(page), 10) || 0, {
      timeout: 10_000,
    })
    .toBeGreaterThanOrEqual(50);
  // In the page: every change of the count, and every frame, with where the
  // active match is drawn.
  await page.evaluate(() => {
    const count = document.querySelector('[data-find-count]');
    const list = document.querySelector('[data-channel-message-list]');
    const probe = () => {
      const text = count?.textContent ?? '';
      const active = [...(CSS.highlights.get('find-match-active') ?? [])];
      const row =
        active[0]?.startContainer.parentElement?.closest('[data-find-row]');
      const rect = row?.getBoundingClientRect();
      const view = list?.getBoundingClientRect();
      return {
        t: performance.now(),
        text,
        at: Number(text.split(' of ')[0]) || 0,
        revealing: !!count?.querySelector(
          ':scope > :not(.invisible) [aria-hidden]'
        ),
        row: row?.getAttribute('data-find-row') ?? null,
        top: rect ? Math.round(rect.top) : null,
        inView:
          !!rect &&
          !!view &&
          rect.bottom > Math.max(view.top, 0) &&
          rect.top < Math.min(view.bottom, window.innerHeight),
      };
    };
    type Sample = ReturnType<typeof probe>;
    const record: { changes: Sample[]; frames: Sample[]; on: boolean } = {
      changes: [probe()],
      frames: [],
      on: true,
    };
    (window as unknown as { findHold: typeof record }).findHold = record;
    if (count?.parentElement)
      new MutationObserver(() => {
        if (record.on) record.changes.push(probe());
      }).observe(count.parentElement, {
        childList: true,
        subtree: true,
        characterData: true,
        attributes: true,
      });
    const tick = () => {
      if (!record.on) return;
      record.frames.push(probe());
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
    const tasks: { start: number; duration: number }[] = [];
    (window as unknown as { findTasks: typeof tasks }).findTasks = tasks;
    new PerformanceObserver((list) => {
      for (const entry of list.getEntries())
        tasks.push({ start: entry.startTime, duration: entry.duration });
    }).observe({ entryTypes: ['longtask'] });
    const keys: number[] = [];
    (window as unknown as { findKeys: typeof keys }).findKeys = keys;
    document.addEventListener(
      'keydown',
      (event) => {
        if (event.key === 'Enter') keys.push(performance.now());
      },
      true
    );
  });
  const holdStart = log.length;
  const holdMs = 5000;
  const started = Date.now();
  await page.keyboard.down('Enter');
  while (Date.now() - started < holdMs) {
    await page.waitForTimeout(30);
    await page.keyboard.down('Enter');
  }
  await page.keyboard.up('Enter');
  const releasedAt = await page.evaluate(() => performance.now());
  await page.waitForTimeout(2000);
  const { changes, frames } = await page.evaluate(() => {
    const record = (
      window as unknown as {
        findHold: { changes: unknown[]; frames: unknown[]; on: boolean };
      }
    ).findHold;
    record.on = false;
    return record;
  });
  type Sample = {
    t: number;
    text: string;
    at: number;
    revealing: boolean;
    row: string | null;
    top: number | null;
    inView: boolean;
  };
  const held = (changes as Sample[]).filter((c) => c.t <= releasedAt + 30);
  const later = (changes as Sample[]).filter((c) => c.t > releasedAt + 30);
  // Steps, and the time between them while the key was held.
  const gaps: number[] = [];
  let lastAt = held[0].at;
  let lastT = held[0].t;
  let steps = 0;
  for (const c of held)
    if (c.at !== lastAt) {
      gaps.push(c.t - lastT);
      lastAt = c.at;
      lastT = c.t;
      steps++;
    }
  gaps.push(releasedAt - lastT);
  // The count changed while the match on screen stayed: the index, or the
  // total alone.
  let indexWithoutView = 0;
  let totalOnly = 0;
  const allFrames = frames as Sample[];
  for (let i = 1; i < held.length; i++) {
    const before = held[i - 1];
    const now = held[i];
    if (now.text === before.text) continue;
    if (now.at === before.at) totalOnly++;
    else if (!now.inView || now.revealing) indexWithoutView++;
  }
  // A shown match that moved on screen after it was shown: a jump.
  let maxShiftPx = 0;
  for (let i = 2; i < allFrames.length; i++) {
    const [a, b, c] = [allFrames[i - 2], allFrames[i - 1], allFrames[i]];
    if (c.t > releasedAt) break;
    if (!c.row || c.row !== b.row || b.row !== a.row) continue;
    if (!a.inView || a.revealing || b.revealing || c.revealing) continue;
    if (b.top === null || c.top === null) continue;
    maxShiftPx = Math.max(maxShiftPx, Math.abs(c.top - b.top));
  }
  const timelineWhileHeld = timelines(log, holdStart);
  const { tasks, keys } = await page.evaluate(() => ({
    tasks: (
      window as unknown as { findTasks: { start: number; duration: number }[] }
    ).findTasks,
    keys: (window as unknown as { findKeys: number[] }).findKeys,
  }));
  const heldTasks = tasks.filter(
    (t) => t.start >= held[0].t && t.start <= releasedAt
  );
  record('S17', {
    holdMs,
    latencyMs: 150,
    matchesStepped: steps,
    matchesPerSecond: Math.round((steps / (holdMs / 1000)) * 10) / 10,
    longestStallMs: Math.round(Math.max(...gaps)),
    stallsOver150Ms: gaps.filter((g) => g > 150).length,
    windowReplacements: timelineWhileHeld.filter((t) => t.around).length,
    contiguousPages: timelineWhileHeld.filter((t) => t.cursor).length,
    countIndexChangedWithoutView: indexWithoutView,
    countTotalOnlyChanges: totalOnly,
    shownMatchMovedPx: maxShiftPx,
    movedAfterRelease: later.filter((c) => c.at !== held.at(-1)?.at).length,
    keysDelivered: keys.filter((k) => k >= held[0].t && k <= releasedAt).length,
    mainThreadBusyMs: Math.round(
      heldTasks.reduce((total, task) => total + task.duration, 0)
    ),
  });
  expect(steps / (holdMs / 1000)).toBeGreaterThanOrEqual(8);
  expect(Math.max(...gaps)).toBeLessThanOrEqual(150);
  expect(timelineWhileHeld.filter((t) => t.around)).toHaveLength(0);
  expect(indexWithoutView).toBe(0);
  expect(later.filter((c) => c.at !== held.at(-1)?.at)).toHaveLength(0);
});
