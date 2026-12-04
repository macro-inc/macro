import { createRoot, createSignal } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createListFindController } from './create-list-find-controller';
import type { ListFindHit, ListFindHydration } from './list-find-matches';
import { mergeFindHits } from './list-find-matches';

type Row = { id: string; title: string; header?: boolean };

/**
 * A list as the find sees it, with the operations a list query has that a
 * find must never call: refreshing, invalidating or replacing its rows.
 */
function createHarness(options: {
  rows: Row[];
  hasMore?: () => boolean;
  /** Undefined reads nothing beyond the loaded rows. */
  read?: (term: string, signal: AbortSignal) => Promise<ListFindHydration>;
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
    const read = vi.fn(
      options.read ??
        (async () => ({
          hits: [],
          source: 'local' as const,
          loadedOnlyKinds: [],
          truncated: false,
        }))
    );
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
        : { listKey: () => 'list-query', read },
    });
    return { find, list, read, dispose };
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

  it('typing finds without refreshing, paging or scrolling the list', async () => {
    const harness = createHarness({ rows: ROWS, hasMore: () => true });
    harness.find.open();

    for (const value of ['p', 'pl', 'pla', 'plan']) {
      harness.find.setQuery(value);
    }
    expect(harness.find.matchCount()).toBe(2);
    await vi.advanceTimersByTimeAsync(500);

    expect(harness.read).toHaveBeenCalledTimes(1);
    expect(harness.read.mock.calls[0]?.[0]).toBe('plan');
    expect(harness.list.scrollToIndex).not.toHaveBeenCalled();
    expect(harness.list.loadMore).not.toHaveBeenCalled();
    expect(harness.list.refresh).not.toHaveBeenCalled();
    expect(harness.list.invalidate).not.toHaveBeenCalled();
    harness.dispose();
  });

  it('abandons the read of a term typed over', async () => {
    const signals: AbortSignal[] = [];
    const harness = createHarness({
      rows: ROWS,
      read: (_term, signal) => {
        signals.push(signal);
        return new Promise(() => {});
      },
    });
    harness.find.open();
    harness.find.setQuery('plan');
    await vi.advanceTimersByTimeAsync(500);
    harness.find.setQuery('budget');
    await vi.advanceTimersByTimeAsync(500);

    expect(signals.map((signal) => signal.aborted)).toEqual([true, false]);
    harness.dispose();
  });

  it('counts matches below the loaded rows and pages forward to reach them', async () => {
    const harness = createHarness({
      rows: ROWS,
      hasMore: () => true,
      read: async () => ({
        hits: [{ key: 'b' }, { key: 'c' }, { key: 'd' }],
        source: 'server',
        loadedOnlyKinds: [],
        truncated: false,
      }),
    });
    harness.find.open();
    harness.find.setQuery('plan');
    await vi.advanceTimersByTimeAsync(500);
    expect(harness.find.matchCount()).toBe(3);
    expect(harness.find.source()).toBe('server');

    harness.find.next();
    expect(harness.find.activeIndex()).toBe(1);
    expect(harness.list.scrollToIndex).toHaveBeenLastCalledWith(2);

    harness.find.next();
    harness.find.next();
    expect(harness.find.activeIndex()).toBe(3);
    expect(harness.list.loadMore).toHaveBeenCalledWith({ key: 'd' });

    // The page lands, appended below the loaded rows.
    harness.list.setRows([...ROWS, { id: 'd', title: 'Plan B' }]);
    await vi.advanceTimersByTimeAsync(0);
    expect(harness.list.scrollToIndex).toHaveBeenLastCalledWith(4);

    // Shift+Enter steps back, and wraps from the first match.
    harness.find.previous();
    expect(harness.find.activeIndex()).toBe(2);
    harness.find.previous();
    harness.find.previous();
    expect(harness.find.activeIndex()).toBe(3);
    expect(harness.list.refresh).not.toHaveBeenCalled();
    harness.dispose();
  });

  it('says the count covers loaded rows only for kinds it could not read', async () => {
    const harness = createHarness({
      rows: ROWS,
      read: async () => ({
        hits: [{ key: 'b' }],
        source: 'server',
        loadedOnlyKinds: ['chat'],
        truncated: false,
      }),
    });
    harness.find.open();
    harness.find.setQuery('plan');
    await vi.advanceTimersByTimeAsync(500);

    expect(harness.find.matchCount()).toBe(2);
    expect(harness.find.inLoadedRowsOnly()).toBe(true);
    harness.dispose();
  });

  it('pages past the last loaded match of a find with no full read', async () => {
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

  it('Escape gives the focus back to what had it when the bar opened', () => {
    const harness = createHarness({ rows: ROWS });
    const origin = document.createElement('button');
    const input = document.createElement('input');
    document.body.append(origin, input);
    origin.focus();

    harness.find.open();
    harness.find.setInputEl(input);
    input.focus();
    harness.find.setQuery('plan');
    harness.find.close();

    expect(document.activeElement).toBe(origin);
    expect(harness.find.isOpen()).toBe(false);
    expect(harness.find.query()).toBe('');
    origin.remove();
    input.remove();
    harness.dispose();
  });
});
