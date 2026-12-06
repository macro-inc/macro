import { createRoot, createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createListFindController } from './create-list-find-controller';
import type {
  ListFindHit,
  ListFindPager,
  ListFindSnapshot,
} from './list-find-matches';
import { mergeFindHits } from './list-find-matches';

type Row = { id: string; title: string; header?: boolean };

/**
 * A pager over fixed pages of hits that counts its reads. `hold` keeps each
 * read in flight until the test releases it.
 */
function createFakePager(pages: string[][], options: { hold?: boolean } = {}) {
  let read = 0;
  const signals: AbortSignal[] = [];
  const releases: Array<() => void> = [];
  const snapshotAt = (count: number): ListFindSnapshot => ({
    hits: pages.slice(0, count).flatMap((page) => page.map((key) => ({ key }))),
    hasMore: count < pages.length,
    source: 'server',
    loadedOnlyKinds: [],
  });
  const pager: ListFindPager = {
    snapshot: () => (read === 0 ? undefined : snapshotAt(read)),
    next: async (signal) => {
      signals.push(signal);
      if (options.hold) {
        await new Promise<void>((resolve) => releases.push(resolve));
      }
      if (signal.aborted) return pager.snapshot();
      read += 1;
      return snapshotAt(read);
    },
  };
  return {
    pager,
    signals,
    reads: () => signals.length,
    release: () => releases.shift()?.(),
  };
}

/**
 * A list as the find sees it, with the operations a list query has that a
 * find must never call: refreshing, invalidating or replacing its rows.
 */
function createHarness(options: {
  rows: Row[];
  hasMore?: () => boolean;
  pagers?: Record<string, ListFindPager>;
  noReader?: boolean;
}) {
  return createRoot((dispose) => {
    const [rows, setRows] = createSignal<readonly Row[]>(options.rows);
    const list = {
      refresh: vi.fn(),
      invalidate: vi.fn(),
      setRows,
      scrollToIndex: vi.fn<(index: number) => void>(),
      loadMore: vi.fn<(hit: ListFindHit) => Promise<void>>(async () => {}),
    };
    const find = createListFindController<Row>({
      viewKind: 'test',
      rows,
      keyOf: (row) => (row.header ? undefined : row.id),
      textOf: (row) => row.title,
      root: () => undefined,
      scrollToIndex: list.scrollToIndex,
      paging: {
        hasMore: () => options.hasMore?.() ?? false,
        loadMore: list.loadMore,
      },
      reader: options.noReader
        ? undefined
        : {
            listKey: () => 'list-query',
            pager: (term) => options.pagers?.[term],
          },
    });
    return { find, list, dispose };
  });
}

const ROWS: Row[] = [
  { id: 'h', title: 'Today', header: true },
  { id: 'a', title: 'Budget review' },
  { id: 'b', title: 'Launch plan' },
  { id: 'c', title: 'Plan for Q3' },
];

describe('mergeFindHits', () => {
  it('keeps the loaded order and places later hits after the match they follow', () => {
    const merged = mergeFindHits(
      [{ key: 'b' }, { key: 'loaded-only' }, { key: 'c' }],
      [{ key: 'b' }, { key: 'c' }, { key: 'below-1' }, { key: 'below-2' }]
    );

    expect(merged.map((hit) => hit.key)).toEqual([
      'b',
      'loaded-only',
      'c',
      'below-1',
      'below-2',
    ]);
  });

  it('puts an unloaded hit of an earlier group before later loaded matches', () => {
    const merged = mergeFindHits(
      [
        { key: 'a', group: 'todo' },
        { key: 'z', group: 'done' },
      ],
      [
        { key: 'a', group: 'todo' },
        { key: 'unloaded', group: 'todo' },
        { key: 'z', group: 'done' },
      ]
    );

    expect(merged.map((hit) => hit.key)).toEqual(['a', 'unloaded', 'z']);
  });
});

describe('createListFindController', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('typing reads one page and never refreshes, pages or scrolls the list', async () => {
    const plan = createFakePager([['b', 'c'], ['d']]);
    const harness = createHarness({
      rows: ROWS,
      hasMore: () => true,
      pagers: { plan: plan.pager },
    });
    harness.find.open();

    for (const value of ['p', 'pl', 'pla', 'plan']) {
      harness.find.setQuery(value);
    }
    expect(harness.find.matchCount()).toBe(2);
    await vi.advanceTimersByTimeAsync(500);

    expect(plan.reads()).toBe(1);
    expect(harness.find.hasMoreMatches()).toBe(true);
    expect(harness.list.scrollToIndex).not.toHaveBeenCalled();
    expect(harness.list.loadMore).not.toHaveBeenCalled();
    expect(harness.list.refresh).not.toHaveBeenCalled();
    expect(harness.list.invalidate).not.toHaveBeenCalled();
    harness.dispose();
  });

  it('abandons the read of a term typed over', async () => {
    const plan = createFakePager([['b']], { hold: true });
    const budget = createFakePager([['a']]);
    const harness = createHarness({
      rows: ROWS,
      pagers: { plan: plan.pager, budget: budget.pager },
    });
    harness.find.open();
    harness.find.setQuery('plan');
    await vi.advanceTimersByTimeAsync(500);
    harness.find.setQuery('budget');
    await vi.advanceTimersByTimeAsync(500);

    expect(plan.signals.map((signal) => signal.aborted)).toEqual([true]);
    expect(budget.reads()).toBe(1);
    harness.dispose();
  });

  it('reads the next page only as a step nears the end, one page at a time', async () => {
    const pages = [
      Array.from({ length: 10 }, (_, i) => `p1-${i}`),
      Array.from({ length: 10 }, (_, i) => `p2-${i}`),
    ];
    const plan = createFakePager(pages, { hold: true });
    const harness = createHarness({ rows: ROWS, pagers: { plan: plan.pager } });
    harness.find.open();
    harness.find.setQuery('plan');
    await vi.advanceTimersByTimeAsync(500);
    plan.release();
    await vi.advanceTimersByTimeAsync(0);
    // The loaded matches b and c, then the page's ten.
    expect(harness.find.matchCount()).toBe(12);

    for (let step = 0; step < 6; step += 1) harness.find.next();
    expect(plan.reads()).toBe(1);

    // The seventh match is within five of the twelfth: the next page.
    harness.find.next();
    harness.find.next();
    expect(plan.reads()).toBe(2);
    harness.find.next();
    expect(plan.reads()).toBe(2);

    plan.release();
    await vi.advanceTimersByTimeAsync(0);
    expect(harness.find.matchCount()).toBe(22);
    expect(harness.find.hasMoreMatches()).toBe(false);
    harness.dispose();
  });

  it('drops a step taken while the next page loads, then steps on from where it was', async () => {
    const plan = createFakePager([['b', 'c'], ['d']], { hold: true });
    const harness = createHarness({
      rows: [...ROWS, { id: 'd', title: 'Other' }],
      pagers: { plan: plan.pager },
    });
    harness.find.open();
    harness.find.setQuery('plan');
    await vi.advanceTimersByTimeAsync(500);
    plan.release();
    await vi.advanceTimersByTimeAsync(0);

    harness.find.next();
    harness.find.next();
    expect(harness.find.activeIndex()).toBe(2);
    expect(plan.reads()).toBe(2);
    // A held key's repeat past the last known match while the next page is
    // in flight: dropped, so the page's arrival moves nothing.
    harness.find.next({ repeat: true });
    expect(harness.find.activeIndex()).toBe(2);
    plan.release();
    await vi.advanceTimersByTimeAsync(0);
    expect(harness.find.activeIndex()).toBe(2);
    harness.find.next();
    expect(harness.find.activeIndex()).toBe(3);

    // Exhausted: Enter wraps and reads nothing more.
    harness.find.next();
    expect(harness.find.activeIndex()).toBe(1);
    expect(plan.reads()).toBe(2);
    harness.dispose();
  });

  it('a single press past the last known match moves when the page lands', async () => {
    const plan = createFakePager([['b', 'c'], ['d']], { hold: true });
    const harness = createHarness({
      rows: [...ROWS, { id: 'd', title: 'Other' }],
      pagers: { plan: plan.pager },
    });
    harness.find.open();
    harness.find.setQuery('plan');
    await vi.advanceTimersByTimeAsync(500);
    plan.release();
    await vi.advanceTimersByTimeAsync(0);
    harness.find.next();
    harness.find.next();
    harness.find.next();
    expect(harness.find.activeIndex()).toBe(2);
    plan.release();
    await vi.advanceTimersByTimeAsync(0);
    expect(harness.find.activeIndex()).toBe(3);
    harness.dispose();
  });

  it('a held Enter moves only as fast as matches show, and nothing moves after it', async () => {
    // The server's matches, the loaded b and c among them.
    const pages = [
      ['b', 'c', ...Array.from({ length: 8 }, (_, i) => `p1-${i}`)],
      Array.from({ length: 10 }, (_, i) => `p2-${i}`),
    ];
    const plan = createFakePager(pages, { hold: true });
    const shown = pages
      .flat()
      .filter((id) => id !== 'b' && id !== 'c')
      .map((id) => ({ id, title: 'Other' }));
    const harness = createHarness({
      rows: [...ROWS, ...shown],
      pagers: { plan: plan.pager },
    });
    harness.find.open();
    harness.find.setQuery('plan');
    await vi.advanceTimersByTimeAsync(500);
    plan.release();
    await vi.advanceTimersByTimeAsync(0);
    expect(harness.find.matchCount()).toBe(10);

    // Repeats faster than the page: each loaded match shows at once; at the
    // end of the known ones the repeats are dropped while the page loads.
    harness.find.next();
    for (let repeat = 0; repeat < 29; repeat += 1) {
      harness.find.next({ repeat: true });
    }
    expect(harness.find.activeIndex()).toBe(10);
    expect(plan.reads()).toBe(2);

    // The page landing moves nothing, nor does the release.
    plan.release();
    await vi.advanceTimersByTimeAsync(1000);
    expect(harness.find.activeIndex()).toBe(10);

    // A repeat after it lands moves one match.
    harness.find.next({ repeat: true });
    expect(harness.find.activeIndex()).toBe(11);
    harness.dispose();
  });

  it('a match below the loaded rows becomes active only once it shows, and steps wait for it', async () => {
    const plan = createFakePager([['b', 'c', 'd', 'e']]);
    let land: () => void = () => {};
    const harness = createHarness({
      rows: [...ROWS, { id: 'e', title: 'Other' }],
      hasMore: () => true,
      pagers: { plan: plan.pager },
    });
    harness.list.loadMore.mockImplementation(
      () =>
        new Promise<void>((resolve) => {
          land = () => {
            harness.list.setRows([
              ...ROWS,
              { id: 'd', title: 'Plan B' },
              { id: 'e', title: 'Other' },
            ]);
            resolve();
          };
        })
    );
    harness.find.open();
    harness.find.setQuery('plan');
    await vi.advanceTimersByTimeAsync(500);

    harness.find.next();
    harness.find.next();
    expect(harness.find.activeIndex()).toBe(2);
    // d is below the loaded rows: its page loads, and the count stays on c.
    harness.find.next();
    expect(harness.list.loadMore).toHaveBeenCalledWith({ key: 'd' });
    expect(harness.find.activeIndex()).toBe(2);
    expect(harness.find.progress()).toBeUndefined();
    // Repeats while it loads are dropped.
    harness.find.next();
    harness.find.next();
    expect(harness.list.loadMore).toHaveBeenCalledTimes(1);

    land();
    await vi.advanceTimersByTimeAsync(0);
    expect(harness.find.activeIndex()).toBe(3);
    expect(harness.list.scrollToIndex).toHaveBeenLastCalledWith(4);
    harness.find.next();
    expect(harness.find.activeIndex()).toBe(4);
    expect(harness.list.refresh).not.toHaveBeenCalled();
    harness.dispose();
  });

  it('pages past the last loaded match of a find with no read', async () => {
    let more = true;
    const harness = createHarness({
      rows: ROWS,
      hasMore: () => more,
      noReader: true,
    });
    harness.find.open();
    harness.find.setQuery('budget');
    await vi.advanceTimersByTimeAsync(500);
    expect(harness.find.inLoadedRowsOnly()).toBe(true);

    harness.find.next();
    expect(harness.find.activeIndex()).toBe(1);
    expect(harness.list.loadMore).not.toHaveBeenCalled();

    // Enter on the last match loads the next page and lands on its match.
    harness.find.next();
    expect(harness.list.loadMore).toHaveBeenCalledTimes(1);
    more = false;
    harness.list.setRows([...ROWS, { id: 'e', title: 'Budget 2027' }]);
    await vi.advanceTimersByTimeAsync(0);
    expect(harness.find.activeIndex()).toBe(2);
    expect(harness.list.scrollToIndex).toHaveBeenLastCalledWith(4);

    // With no more pages, Enter wraps to the first match.
    harness.find.next();
    expect(harness.find.activeIndex()).toBe(1);
    harness.dispose();
  });

  it('opening again on the same term reuses its pages', async () => {
    const plan = createFakePager([['b', 'c'], ['d']]);
    const harness = createHarness({ rows: ROWS, pagers: { plan: plan.pager } });
    harness.find.open();
    harness.find.setQuery('plan');
    await vi.advanceTimersByTimeAsync(500);
    harness.find.close();

    harness.find.open();
    harness.find.setQuery('plan');
    await vi.advanceTimersByTimeAsync(500);

    expect(plan.reads()).toBe(1);
    expect(harness.find.matchCount()).toBe(2);
    harness.dispose();
  });

  it('Escape aborts the page in flight and gives the focus back', async () => {
    const plan = createFakePager([['b']], { hold: true });
    const harness = createHarness({ rows: ROWS, pagers: { plan: plan.pager } });
    const origin = document.createElement('button');
    const input = document.createElement('input');
    document.body.append(origin, input);
    origin.focus();

    harness.find.open();
    harness.find.setInputEl(input);
    input.focus();
    harness.find.setQuery('plan');
    await vi.advanceTimersByTimeAsync(500);
    harness.find.close();

    expect(plan.signals.map((signal) => signal.aborted)).toEqual([true]);
    expect(document.activeElement).toBe(origin);
    expect(harness.find.isOpen()).toBe(false);
    origin.remove();
    input.remove();
    harness.dispose();
  });
});
