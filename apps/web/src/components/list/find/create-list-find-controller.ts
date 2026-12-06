import {
  createFindBarFocus,
  type FindBarController,
  type FindBarField,
} from '@core/component/createFindBarController';
import { fireAndForget } from '@core/util/fireAndForget';
import { createSolidMachine, solidScope } from '@macro-inc/machine/solid';
import { Telemetry } from '@macro-inc/observability';
import {
  type Accessor,
  batch,
  createEffect,
  createMemo,
  createSignal,
  onCleanup,
  untrack,
} from 'solid-js';
import { createListFindHighlights } from './list-find-highlight';
import {
  FIND_JUMP_MACHINE,
  FIND_READ_MACHINE,
  type FindJumpEvent,
  type FindJumpState,
  type FindReadEvent,
  type FindReadState,
  MAX_JUMP_PAGES,
} from './list-find-machine';
import {
  findTerm,
  type ListFindHit,
  type ListFindPager,
  type ListFindSnapshot,
  type ListFindSource,
  mergeFindHits,
  textMatchesTerm,
} from './list-find-matches';

/** The list's next page in its own order, for a jump past its loaded rows. */
const NEXT_PAGE: ListFindHit = { key: '' };

/** How long typing settles before the first page is read. */
const READ_DELAY_MS = 120;

/**
 * How close to the end of the known matches a step asks for the next page,
 * so the page has usually landed by the time the steps reach it.
 */
const PREFETCH_DISTANCE = 5;

/**
 * The list's next page toward a match below its loaded rows. The list loads
 * it as scrolling would: appended, nothing above it changed or read again.
 */
export type ListFindPaging = {
  /**
   * Whether a page can still bring `hit` into the loaded rows. A hit with no
   * group asks for the list's next page in its own order.
   */
  hasMore: (hit: ListFindHit) => boolean;
  loadMore: (hit: ListFindHit) => Promise<void>;
  /**
   * Loads every page down to `hit` at once, by the cheapest pages the list
   * has (id-only gap pages), reporting the rows loaded so far. Without it a
   * jump loads the list's ordinary pages one at a time, up to a cap.
   */
  loadThrough?: (
    hit: ListFindHit,
    signal: AbortSignal,
    onProgress: (rows: number) => void
  ) => Promise<void>;
};

/** Reads of the list's own query, one pager per term. */
export type ListFindReader = {
  /**
   * The list's query identity (filters, sort, grouping), or undefined when
   * the list can't be read beyond its loaded rows (a search's results).
   */
  listKey: Accessor<string | undefined>;
  /**
   * The pages of `term` over the list's current query. The same term again
   * (after Escape, say) gives back the pager with the pages it read, so they
   * are not read again.
   */
  pager: (term: string) => ListFindPager | undefined;
};

export type CreateListFindControllerOptions<TRow> = {
  /** Telemetry's `view.kind`, such as `soup.recent`. */
  viewKind: string;
  /** The list's own items, in display order, headers included. */
  rows: Accessor<readonly TRow[]>;
  /** A row's find key, or undefined for a row a find skips (a header). */
  keyOf: (row: TRow) => string | undefined;
  /** The text the row shows: its title and visible secondary fields. */
  textOf: (row: TRow) => string;
  /** The group a row sits in, for a grouped list. */
  groupOf?: (row: TRow) => string | undefined;
  /** Whether a match read in the background shows (its group is open). */
  isHitShown?: (hit: ListFindHit) => boolean;
  /** The element the rows render in, for highlights. */
  root: Accessor<HTMLElement | undefined>;
  /** Scrolls a loaded row into view; never moves list focus or selection. */
  scrollToIndex: (index: number) => void;
  /** The first row on screen, where the first jump starts looking. */
  firstVisibleIndex?: () => number | undefined;
  paging?: ListFindPaging;
  reader?: ListFindReader;
  /** Moves the typed text into the list's own search (its Cmd+Shift+F). */
  searchInList?: (text: string) => void;
  fallbackFocus?: () => void;
};

/** A jump that is loading list pages to reach its match. */
export type ListFindProgress = { rows?: number; pages: number };

/** A step's key event: a held key's repeat waits for nothing. */
export type ListFindStep = { repeat?: boolean };

export type ListFindController = FindBarController & {
  next: (step?: ListFindStep) => void;
  previous: (step?: ListFindStep) => void;
  /** The match on screen the count names, once a step has shown one. */
  activeKey: Accessor<string | undefined>;
  /** Every match known so far. */
  matchCount: Accessor<number>;
  /** More matches follow the known ones ("3 of 50+"). */
  hasMoreMatches: Accessor<boolean>;
  /** The exact number of matches, when the source gave it. */
  totalMatches: Accessor<number | undefined>;
  /** Whether the first page of the term is still being read. */
  isReading: Accessor<boolean>;
  /** Where the read matches came from, or undefined for the loaded rows only. */
  source: Accessor<ListFindSource | undefined>;
  /**
   * The count covers the loaded rows only for some rows (kinds the read can't
   * match, a list with no read, a failed read).
   */
  inLoadedRowsOnly: Accessor<boolean>;
  /** A jump loading the list toward its match, shown in the bar. */
  progress: Accessor<ListFindProgress | undefined>;
  canSearchInList: () => boolean;
  searchInList: () => void;
};

/**
 * Cmd+F inside a list: finds within exactly the list on screen and never
 * changes it. Typing highlights the matches on screen at once and reads the
 * first page of the list's own query with the term; each later page is read
 * only because a step came near the end of the matches known so far. Enter
 * scrolls to the next match, loading list pages when it is below the loaded
 * rows.
 *
 * Satisfies `FindBarController`, so `FindBar` renders it. Nothing here
 * refetches, filters, sorts or scrolls the list while typing.
 */
export function createListFindController<TRow>(
  options: CreateListFindControllerOptions<TRow>
): ListFindController {
  const [isOpen, setIsOpen] = createSignal(false);
  const [query, setQueryValue] = createSignal('');
  const [activeKey, setActiveKey] = createSignal<string>();
  const [inputEl, setInputEl] = createSignal<FindBarField>();
  const [throughRows, setThroughRows] = createSignal<number>();
  const focus = createFindBarFocus({
    isOpen,
    inputEl,
    fallbackFocus: options.fallbackFocus,
  });
  const term = createMemo(() => findTerm(query()));

  // Reads one page of the current term's pager and reports it to the read
  // machine; an aborted read reports nothing.
  const readPage = async (
    pager: ListFindPager,
    read: { term: string; listKey: string },
    signal: AbortSignal,
    dispatch: (event: FindReadEvent) => void
  ) => {
    const span = Telemetry.span('find.query', {
      attributes: { 'view.kind': options.viewKind },
    });
    const started = performance.now();
    try {
      const snapshot = await span.run(() => pager.next(signal));
      if (signal.aborted) return;
      span.setAttr('match.count', snapshot?.hits.length ?? 0);
      if (snapshot) span.setAttr('match.source', snapshot.source);
      dispatch({ t: 'read', ...read, snapshot });
    } catch (error) {
      if (signal.aborted) return;
      span.error(error);
      dispatch({ t: 'read-failed', ...read });
    } finally {
      span.setAttr('duration_ms', Math.round(performance.now() - started));
      span.end();
    }
  };

  const pagerFor = (state: { term: string; listKey: string }) =>
    state.listKey ? options.reader?.pager(state.term) : undefined;

  const readMachine = createSolidMachine<FindReadState, FindReadEvent>({
    initial: { t: 'closed' },
    def: FIND_READ_MACHINE,
    scopes: {
      // The first page, once typing settles. A term read before (the bar
      // closed and opened again) keeps its pages and reads nothing.
      reading: (state, dispatch) => {
        const read = { term: state.term, listKey: state.listKey };
        const pager = pagerFor(state);
        const known = pager?.snapshot();
        if (!pager || known) {
          dispatch({ t: 'read', ...read, snapshot: known });
          return;
        }
        const abort = new AbortController();
        const timer = setTimeout(() => {
          fireAndForget(
            readPage(pager, read, abort.signal, dispatch),
            'list-find.read'
          );
        }, READ_DELAY_MS);
        return () => {
          clearTimeout(timer);
          abort.abort();
        };
      },
      // One later page, asked for by a step.
      paging: (state, dispatch) => {
        const read = { term: state.term, listKey: state.listKey };
        const pager = pagerFor(state);
        if (!pager) {
          dispatch({ t: 'read', ...read, snapshot: state.snapshot });
          return;
        }
        const abort = new AbortController();
        fireAndForget(
          readPage(pager, read, abort.signal, dispatch),
          'list-find.page'
        );
        return () => abort.abort();
      },
    },
  });

  // One read per term and list query. A list without a reader, or one whose
  // rows can't be read beyond the loaded ones, still runs through the machine
  // with a fixed key, which settles at once with no snapshot.
  createEffect(() => {
    if (!isOpen()) return;
    const listKey = options.reader?.listKey() ?? '';
    readMachine.dispatch({ t: 'query', term: term(), listKey });
  });

  const snapshot = (): ListFindSnapshot | undefined => {
    const state = readMachine.state();
    return state.t === 'ready' || state.t === 'paging'
      ? state.snapshot
      : undefined;
  };

  const rowIndexByKey = createMemo(() => {
    const indexes = new Map<string, number>();
    options.rows().forEach((row, index) => {
      const key = options.keyOf(row);
      if (key !== undefined && !indexes.has(key)) indexes.set(key, index);
    });
    return indexes;
  });

  const loadedHits = createMemo((): ListFindHit[] => {
    const current = term();
    if (!isOpen() || !current) return [];
    const hits: ListFindHit[] = [];
    const seen = new Set<string>();
    for (const row of options.rows()) {
      const key = options.keyOf(row);
      if (key === undefined || seen.has(key)) continue;
      if (!textMatchesTerm(options.textOf(row), current)) continue;
      seen.add(key);
      hits.push({ key, group: options.groupOf?.(row) });
    }
    return hits;
  });

  const matches = createMemo(() => {
    const shown = options.isHitShown;
    const read = snapshot()?.hits.filter((hit) => !shown || shown(hit));
    return mergeFindHits(loadedHits(), read);
  });
  const matchKeys = createMemo(() => new Set(matches().map((hit) => hit.key)));

  const activeIndex = () => {
    const key = activeKey();
    if (key === undefined) return 0;
    return matches().findIndex((hit) => hit.key === key) + 1;
  };

  createListFindHighlights({
    root: options.root,
    term: () => (isOpen() ? term() : undefined),
    isMatch: (key) => matchKeys().has(key),
    matchVersion: matchKeys,
    activeKey,
  });

  const inLoadedRowsOnly = () => {
    if (!term()) return false;
    const state = readMachine.state();
    if (state.t === 'failed') return true;
    if (state.t !== 'ready' && state.t !== 'paging') return false;
    return !state.snapshot || state.snapshot.loadedOnlyKinds.length > 0;
  };

  // A find over the loaded rows only can still reach matches in the list's
  // pages below them, as scrolling would load them.
  const listHasMore = () =>
    inLoadedRowsOnly() && (options.paging?.hasMore(NEXT_PAGE) ?? false);

  const hasMoreMatches = () => {
    const state = readMachine.state();
    if (state.t === 'reading') return false;
    return (snapshot()?.hasMore ?? false) || listHasMore();
  };

  // Asks for the next page of matches when the step lands near the end of the
  // known ones and nothing is in flight.
  const prefetchFrom = (index: number) => {
    const state = readMachine.state();
    if (state.t !== 'ready' || !state.snapshot?.hasMore) return;
    if (matches().length - index > PREFETCH_DISTANCE) return;
    readMachine.dispatch({ t: 'more' });
  };

  // The list's gap pages toward a far match, one reveal's at a time. A jump
  // to another match (a wrap, a new term) cancels the one before, keeping
  // the rows it already brought; Escape stops it.
  let through:
    | { hit: ListFindHit; promise: Promise<void>; abort: AbortController }
    | undefined;
  const loadThrough = async (
    load: NonNullable<ListFindPaging['loadThrough']>,
    hit: ListFindHit
  ) => {
    if (through?.hit.key === hit.key) {
      await through.promise;
      return;
    }
    through?.abort.abort();
    const abort = new AbortController();
    const run = {
      hit,
      abort,
      promise: load(hit, abort.signal, (rows) => {
        if (!abort.signal.aborted) setThroughRows(rows);
      }),
    };
    through = run;
    try {
      await run.promise;
    } finally {
      if (through === run) {
        through = undefined;
        setThroughRows(undefined);
      }
    }
  };
  // A jump that ends before its load does (a newer jump, a cancel) stops it.
  const cancelLoadThrough = (hit: ListFindHit) => {
    if (through?.hit.key !== hit.key) return;
    through.abort.abort();
    through = undefined;
    setThroughRows(undefined);
  };
  const stopLoadingThrough = () => {
    through?.abort.abort();
    through = undefined;
    setThroughRows(undefined);
  };

  const jumpMachine = createSolidMachine<FindJumpState, FindJumpEvent>({
    initial: { t: 'idle' },
    def: FIND_JUMP_MACHINE,
    scopes: {
      seeking: solidScope((state, dispatch) => {
        const span = Telemetry.span('find.reveal', {
          attributes: {
            'view.kind': options.viewKind,
            'find.pages': state.pages,
          },
        });
        let live = true;
        let loading = false;
        onCleanup(() => {
          live = false;
          cancelLoadThrough(state.hit);
          span.end();
        });

        const loadPage = async () => {
          const paging = options.paging;
          if (paging?.loadThrough)
            await loadThrough(paging.loadThrough, state.hit);
          else await paging?.loadMore(state.hit);
          if (live) dispatch({ t: 'paged' });
        };

        // Reveal the row once it is loaded; until then load the list down
        // to it, through its gap pages or one ordinary page at a time. The
        // match becomes the active one only once it is on screen, so the
        // count never names a match the list doesn't show.
        createEffect(() => {
          const index = rowIndexByKey().get(state.hit.key);
          if (index !== undefined) {
            untrack(() => options.scrollToIndex(index));
            setActiveKey(state.hit.key);
            span.setAttr('find.revealed', true);
            dispatch({ t: 'done' });
            return;
          }
          if (loading) return;
          if (!untrack(() => options.paging?.hasMore(state.hit))) {
            // A match the list can't bring (gone since it was read): step
            // past it rather than stall on it.
            setActiveKey(state.hit.key);
            span.setAttr('find.revealed', false);
            dispatch({ t: 'done' });
            return;
          }
          loading = true;
          fireAndForget(loadPage(), 'list-find.page');
        });
      }),
      // Past the last known match: wait for the page of matches in flight,
      // ask for the next one, or for a find over the loaded rows only load
      // the list's next page, until a new match shows; wrap to the first
      // match once nothing more can come.
      extending: solidScope((state, dispatch) => {
        let live = true;
        let loading = false;
        let reads = 0;
        onCleanup(() => {
          live = false;
        });

        const loadPage = async () => {
          await options.paging?.loadMore(NEXT_PAGE);
          if (live) dispatch({ t: 'paged' });
        };

        createEffect(() => {
          const found = matches();
          if (found.length > state.from) {
            untrack(() => jumpTo(state.from));
            return;
          }
          const read = readMachine.state();
          if (read.t === 'reading' || read.t === 'paging') return;
          if (read.t === 'ready' && read.snapshot?.hasMore) {
            reads += 1;
            if (reads > MAX_JUMP_PAGES) {
              dispatch({ t: 'done' });
              return;
            }
            untrack(() => readMachine.dispatch({ t: 'more' }));
            return;
          }
          if (loading) return;
          if (!untrack(listHasMore)) {
            dispatch({ t: 'done' });
            if (found.length > 0) untrack(() => jumpTo(0));
            return;
          }
          loading = true;
          fireAndForget(loadPage(), 'list-find.page');
        });
      }),
    },
  });

  // The first jump starts at the first match on screen or below it, as a
  // browser's find does, rather than at the top of the list.
  const firstJumpIndex = () => {
    const first = options.firstVisibleIndex?.();
    if (first === undefined) return 0;
    const index = matches().findIndex((hit) => {
      const row = rowIndexByKey().get(hit.key);
      return row === undefined || row >= first;
    });
    return Math.max(0, index);
  };

  // Reveals a match; it becomes active once it is on screen.
  const jumpTo = (index: number) => {
    const hit = matches()[index];
    if (!hit) return;
    jumpMachine.dispatch({ t: 'jump', hit });
    prefetchFrom(index);
  };

  // A step is taken only when the last one is on screen: while a reveal (its
  // rows loading) or a page of matches is in flight, a step (a held key's
  // repeat) is dropped, never queued. A held key so moves as fast as the
  // list can show matches, and nothing moves after it is released.
  const stepping = () => jumpMachine.state().t !== 'idle';

  const next = (step: ListFindStep = {}) => {
    if (stepping()) return;
    const count = matches().length;
    const current = activeIndex();
    const target = current === 0 ? firstJumpIndex() : current;
    if (target < count) {
      jumpTo(target);
      return;
    }
    // Past the last known match: this step waits for the next page (or the
    // list's next rows) and moves when it lands; a held key's repeat waits
    // for nothing and is dropped while a page is in flight.
    const read = readMachine.state();
    const loading = read.t === 'reading' || read.t === 'paging';
    if (loading && step.repeat) return;
    if (loading || hasMoreMatches()) {
      jumpMachine.dispatch({ t: 'extend', from: count });
      return;
    }
    if (count > 0) jumpTo(0);
  };

  // The list's matches start at its top, so stepping back pages nothing: it
  // wraps to the last match known.
  const previous = () => {
    if (stepping()) return;
    const count = matches().length;
    if (count === 0) return;
    const current = activeIndex();
    if (current === 0) jumpTo((firstJumpIndex() - 1 + count) % count);
    else jumpTo((current - 2 + count) % count);
  };

  // A new term starts over: nothing is active until the next Enter.
  const setQuery = (value: string) => {
    batch(() => {
      setQueryValue(value);
      setActiveKey(undefined);
    });
    jumpMachine.dispatch({ t: 'cancel' });
    stopLoadingThrough();
  };

  const open = () => {
    if (!isOpen()) {
      Telemetry.span('find.open', {
        attributes: { 'view.kind': options.viewKind },
      }).end();
      focus.remember();
      setIsOpen(true);
      readMachine.dispatch({ t: 'open' });
      return;
    }
    const el = inputEl();
    el?.focus();
    el?.select();
  };

  // Escape aborts every read and jump in flight; the pages already read stay
  // with the reader for the same term.
  const close = () => {
    batch(() => {
      setIsOpen(false);
      setQueryValue('');
      setActiveKey(undefined);
    });
    readMachine.dispatch({ t: 'close' });
    jumpMachine.dispatch({ t: 'cancel' });
    stopLoadingThrough();
    focus.giveBack();
  };

  const progress = (): ListFindProgress | undefined => {
    const state = jumpMachine.state();
    if (state.t !== 'seeking') return undefined;
    const rows = throughRows();
    if (rows === undefined && state.pages === 0) return undefined;
    return { rows, pages: state.pages };
  };

  const searchInList = () => {
    const text = query().trim();
    const handOff = options.searchInList;
    if (!handOff) return;
    close();
    handOff(text);
  };

  return {
    isOpen,
    query,
    setQuery,
    submittedQuery: () => query().trim(),
    activeIndex,
    activeKey,
    // Typing applies at once; Enter always steps.
    hasUnsubmittedChanges: () => false,
    isPending: () => readMachine.state().t === 'reading',
    resultsCount: () => matches().length,
    canNext: () => matches().length > 0 || hasMoreMatches(),
    canPrevious: () => matches().length > 0,
    open,
    close,
    submit: () => next(),
    next,
    previous,
    setInputEl: (el) => setInputEl(el),
    matchCount: () => matches().length,
    hasMoreMatches,
    totalMatches: () => snapshot()?.total,
    isReading: () => readMachine.state().t === 'reading',
    source: () => snapshot()?.source,
    inLoadedRowsOnly,
    progress,
    canSearchInList: () => options.searchInList !== undefined,
    searchInList,
  };
}
