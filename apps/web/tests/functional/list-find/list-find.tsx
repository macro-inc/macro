import '@fontsource-variable/inter';
import '@app/index.css';
import { createListFindController } from '@app/components/list/find/create-list-find-controller';
import { ListFindBar } from '@app/components/list/find/ListFindBar';
import type {
  ListFindHit,
  ListFindPager,
  ListFindSnapshot,
} from '@app/components/list/find/list-find-matches';
import { useListFindHotkeys } from '@app/components/list/find/use-list-find-hotkeys';
import { ListViewport } from '@app/components/list/ListViewport';
import {
  attachGlobalDOMScope,
  useHotKeyRoot,
  useHotkeyDOMScope,
} from '@core/hotkey/hotkeys';
import { createEffect, createSignal, on } from 'solid-js';
import { render } from 'solid-js/web';
import type { VirtualizerHandle } from 'virtua/solid';

/**
 * A 100,000-row list paged 100 at a time, over the real list find
 * controller, find bar, virtualizer and hotkey engine, with a synthetic
 * paged find source. Every request the list and the find make is counted on
 * `window.__find`, so the browser suite asserts on requests, not only on what
 * shows.
 *
 * Row titles hold the terms the suite types: every row "Row N" (dense),
 * "beacon" on 3% (common), "delta" on 143 rows (paging ends), "zephyr" on
 * 1 in 10,000 (rare), and "unicorn" on row 60,000 only (far below).
 */

const PARAMS = new URLSearchParams(location.search);
const TOTAL = 100_000;
const LIST_PAGE = 100;
const FIND_PAGE = 100;
const GAP_PAGE = 5_000;
const LATENCY_MS = Number(PARAMS.get('latency') ?? 40);

type Row = { id: string; title: string };

const titleOf = (index: number) => {
  let title = `Row ${index}`;
  if (index % 33 === 7) title += ' beacon';
  if (index % 700 === 3) title += ' delta';
  if (index % 10_000 === 4321) title += ' zephyr';
  if (index === 60_000) title += ' unicorn';
  return title;
};

const rowAt = (index: number): Row => ({
  id: `r${index}`,
  title: titleOf(index),
});

const rowsFrom = (start: number, count: number) =>
  Array.from({ length: Math.max(0, Math.min(count, TOTAL - start)) }, (_, i) =>
    rowAt(start + i)
  );

type FindRequest = {
  term: string;
  cursor: number;
  aborted: boolean;
  completed: boolean;
};

const counters = {
  listPages: 0,
  gapPages: 0,
  /** Far-row loads running at once, and the most there ever were. */
  gapLoads: 0,
  gapLoadsMax: 0,
  /** Far-row loads ever started. */
  gapLoadsStarted: 0,
  listRefreshes: 0,
  findRequests: [] as FindRequest[],
  highlightLatency: [] as number[],
  /** The active match after every change, with when it changed. */
  active: [] as { index: number; at: number }[],
  /** When each page of matches landed. */
  pageAt: [] as number[],
  focusLatency: [] as number[],
};

/** Resolves after the synthetic network's latency, or rejects on abort. */
const respond = (signal?: AbortSignal) =>
  new Promise<void>((resolve, reject) => {
    const timer = setTimeout(resolve, LATENCY_MS);
    signal?.addEventListener('abort', () => {
      clearTimeout(timer);
      reject(new DOMException('aborted', 'AbortError'));
    });
  });

/** A row inserted at the top while the list is open (a realtime write). */
let inserted = 0;

const [rows, setRows] = createSignal<readonly Row[]>(rowsFrom(0, LIST_PAGE));
const loadedFromSource = () => rows().length - inserted;
const listHasMore = () => loadedFromSource() < TOTAL;

const loadMore = async () => {
  counters.listPages += 1;
  await respond();
  setRows((current) => [
    ...current,
    ...rowsFrom(current.length - inserted, LIST_PAGE),
  ]);
};

// Id-only gap pages: the rows down to a match, a large page at a time.
const loadThrough = async (
  hit: ListFindHit,
  signal: AbortSignal,
  onProgress: (rows: number) => void
) => {
  const target = Number(hit.key.slice(1));
  counters.gapLoadsStarted += 1;
  counters.gapLoads += 1;
  counters.gapLoadsMax = Math.max(counters.gapLoadsMax, counters.gapLoads);
  // A load stops running the moment it is cancelled.
  let running = true;
  const stop = () => {
    if (!running) return;
    running = false;
    counters.gapLoads -= 1;
  };
  signal.addEventListener('abort', stop);
  try {
    while (loadedFromSource() <= target) {
      if (signal.aborted) return;
      counters.gapPages += 1;
      await respond(signal).catch(() => undefined);
      if (signal.aborted) return;
      setRows((current) => [
        ...current,
        ...rowsFrom(current.length - inserted, GAP_PAGE),
      ]);
      onProgress(loadedFromSource());
    }
  } finally {
    stop();
  }
};

/**
 * The synthetic server: the list's rows whose title contains the term, a
 * page of 100 at a time from a cursor, counted with whether it completed or
 * was aborted.
 */
function createPager(term: string): ListFindPager {
  let state: { snapshot: ListFindSnapshot; cursor: number } | undefined;
  return {
    snapshot: () => state?.snapshot,
    next: async (signal) => {
      const cursor = state?.cursor ?? 0;
      const request: FindRequest = {
        term,
        cursor,
        aborted: false,
        completed: false,
      };
      counters.findRequests.push(request);
      try {
        await respond(signal);
      } catch {
        request.aborted = true;
        return state?.snapshot;
      }
      const hits: ListFindHit[] = [...(state?.snapshot.hits ?? [])];
      let index = cursor;
      let found = 0;
      for (; index < TOTAL && found < FIND_PAGE; index += 1) {
        if (titleOf(index).toLowerCase().includes(term)) {
          hits.push({ key: `r${index}` });
          found += 1;
        }
      }
      request.completed = true;
      counters.pageAt.push(performance.now());
      state = {
        cursor: index,
        snapshot: {
          hits,
          hasMore: index < TOTAL,
          source: 'server',
          loadedOnlyKinds: [],
        },
      };
      return state.snapshot;
    },
  };
}

const pagers = new Map<string, ListFindPager>();

function Fixture() {
  useHotKeyRoot();
  const [attachPane, scopeId] = useHotkeyDOMScope('pane');
  const [viewport, setViewport] = createSignal<HTMLDivElement>();
  const [virtualizer, setVirtualizer] = createSignal<VirtualizerHandle>();
  let grid: HTMLDivElement | undefined;

  const find = createListFindController<Row>({
    viewKind: 'fixture',
    rows,
    keyOf: (row) => row.id,
    textOf: (row) => row.title,
    root: viewport,
    scrollToIndex: (index) =>
      virtualizer()?.scrollToIndex(index, { align: 'center' }),
    firstVisibleIndex: () => {
      const handle = virtualizer();
      return handle?.findItemIndex(handle.scrollOffset);
    },
    paging: {
      hasMore: listHasMore,
      loadMore,
      loadThrough: PARAMS.has('no-gap') ? undefined : loadThrough,
    },
    reader: {
      listKey: () => 'fixture-list',
      pager: (term) => {
        let pager = pagers.get(term);
        if (!pager) {
          pager = createPager(term);
          pagers.set(term, pager);
        }
        return pager;
      },
    },
    fallbackFocus: () => grid?.focus(),
  });
  useListFindHotkeys({ scopeId, find });
  createEffect(
    on(find.activeIndex, (index) =>
      counters.active.push({ index, at: performance.now() })
    )
  );

  Object.assign(window, {
    __find: {
      counters,
      rowCount: () => rows().length,
      scrollTop: () => viewport()?.scrollTop ?? 0,
      count: () => find.matchCount(),
      // The active match, and whether its row is in the list's viewport.
      active: () => {
        const key = find.activeKey();
        const index = find.activeIndex();
        const scroller = viewport();
        const row = key
          ? scroller?.querySelector(`[data-list-find-key="${key}"]`)
          : null;
        if (!key || !row || !scroller) return { index, key, shown: false };
        const box = row.getBoundingClientRect();
        const view = scroller.getBoundingClientRect();
        const shown = box.bottom > view.top && box.top < view.bottom;
        return { index, key, shown };
      },
      // A realtime row written at the top of the list while it is open.
      insertRow: (title: string) => {
        inserted += 1;
        setRows((current) => [{ id: `new${inserted}`, title }, ...current]);
      },
      // Drops the pages kept per term, so a term reads its first page again.
      forget: () => pagers.clear(),
      reset: () => {
        counters.findRequests.length = 0;
        counters.listPages = 0;
        counters.gapPages = 0;
        counters.gapLoadsStarted = 0;
        counters.highlightLatency.length = 0;
        counters.focusLatency.length = 0;
      },
    },
  });

  return (
    <div
      ref={(element) => attachGlobalDOMScope(element)}
      class="h-screen bg-page p-6 text-ink"
    >
      <div
        ref={(element) => {
          grid = element;
          attachPane(element);
        }}
        tabIndex={0}
        role="grid"
        aria-label="Rows"
        data-split-panel
        class="relative flex h-full flex-col rounded-xl bg-panel outline-none"
      >
        {find.isOpen() ? (
          <ListFindBar controller={find} listName="Rows" />
        ) : null}
        <ListViewport
          items={rows()}
          focusedIndex={-1}
          ref={setVirtualizer}
          viewportRef={setViewport}
          findKey={(row) => row.id}
        >
          {(row) => (
            <div class="flex h-11 items-center px-4 text-sm">{row.title}</div>
          )}
        </ListViewport>
      </div>
    </div>
  );
}

// Times the find's own work in the page: Cmd+F to a focused field, and a
// keystroke to its first highlight drawn.
let keyAt: number | undefined;
window.addEventListener(
  'keydown',
  (event) => {
    if ((event.metaKey || event.ctrlKey) && event.key === 'f') {
      keyAt = performance.now();
    }
  },
  true
);
document.addEventListener(
  'focusin',
  (event) => {
    if (keyAt === undefined) return;
    if (!(event.target instanceof HTMLInputElement)) return;
    counters.focusLatency.push(performance.now() - keyAt);
    keyAt = undefined;
  },
  true
);
document.addEventListener(
  'input',
  () => {
    const started = performance.now();
    const check = () => {
      if ((CSS.highlights.get('list-find')?.size ?? 0) > 0) {
        counters.highlightLatency.push(performance.now() - started);
        return;
      }
      if (performance.now() - started < 1000) requestAnimationFrame(check);
    };
    requestAnimationFrame(check);
  },
  true
);

const root = document.getElementById('root');
if (root) render(() => <Fixture />, root);
