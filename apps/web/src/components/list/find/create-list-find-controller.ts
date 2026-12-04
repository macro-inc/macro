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
} from './list-find-machine';
import {
  findTerm,
  type ListFindHit,
  type ListFindHydration,
  type ListFindSource,
  mergeFindHits,
  textMatchesTerm,
} from './list-find-matches';

/** The list's next page in its own order, for a jump past its loaded rows. */
const NEXT_PAGE: ListFindHit = { key: '' };

/** How long typing settles before the background read starts. */
const READ_DELAY_MS = 120;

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
};

/** The background read of every match of the list's own query. */
export type ListFindReader = {
  /**
   * The list's query identity (filters, sort, grouping), or undefined when
   * the list can't be read beyond its loaded rows (a search's results).
   */
  listKey: Accessor<string | undefined>;
  read: (
    term: string,
    signal: AbortSignal
  ) => Promise<ListFindHydration | undefined>;
  /** Drops what the reader kept between terms, as the bar closes. */
  reset?: () => void;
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

export type ListFindController = FindBarController & {
  /** Every match known so far. */
  matchCount: Accessor<number>;
  /** Whether the background read is still running. */
  isReading: Accessor<boolean>;
  /** Where the full count came from, or undefined for the loaded rows only. */
  source: Accessor<ListFindSource | undefined>;
  /**
   * The count covers the loaded rows only for some rows (kinds the read can't
   * match, a list with no read, a failed read), or the read stopped at its cap.
   */
  inLoadedRowsOnly: Accessor<boolean>;
  canSearchInList: () => boolean;
  searchInList: () => void;
};

/**
 * Cmd+F inside a list: finds within exactly the list on screen and never
 * changes it. Typing highlights the matches on screen at once, then reads the
 * full match set of the list's own query in the background; Enter scrolls to
 * the next match, loading pages below the loaded rows when it has to.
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
  const focus = createFindBarFocus({
    isOpen,
    inputEl,
    fallbackFocus: options.fallbackFocus,
  });
  const term = createMemo(() => findTerm(query()));

  const readMachine = createSolidMachine<FindReadState, FindReadEvent>({
    initial: { t: 'closed' },
    def: FIND_READ_MACHINE,
    scopes: {
      reading: (state, dispatch) => {
        const reader = options.reader;
        if (!reader) {
          dispatch({
            t: 'read',
            term: state.term,
            listKey: state.listKey,
            result: undefined,
          });
          return;
        }
        const abort = new AbortController();
        const timer = setTimeout(() => {
          fireAndForget(
            runRead(reader, state, abort.signal, dispatch),
            'list-find.read'
          );
        }, READ_DELAY_MS);
        return () => {
          clearTimeout(timer);
          abort.abort();
        };
      },
    },
  });

  // One read per term and list query. A list without a reader, or one whose
  // rows can't be read beyond the loaded ones, still runs through the machine
  // with a fixed key, which settles at once with no result.
  createEffect(() => {
    if (!isOpen()) return;
    const listKey = options.reader?.listKey() ?? '';
    readMachine.dispatch({ t: 'query', term: term(), listKey });
  });

  const runRead = async (
    reader: ListFindReader,
    state: { term: string; listKey: string },
    signal: AbortSignal,
    dispatch: (event: FindReadEvent) => void
  ) => {
    const read = { term: state.term, listKey: state.listKey };
    if (!state.listKey) {
      dispatch({ t: 'read', ...read, result: undefined });
      return;
    }
    const span = Telemetry.span('find.query', {
      attributes: { 'view.kind': options.viewKind },
    });
    const started = performance.now();
    try {
      const result = await span.run(() => reader.read(state.term, signal));
      if (signal.aborted) return;
      span.setAttr('match.count', result?.hits.length ?? 0);
      if (result) span.setAttr('match.source', result.source);
      dispatch({ t: 'read', ...read, result });
    } catch (error) {
      if (signal.aborted) return;
      span.error(error);
      dispatch({ t: 'read-failed', ...read });
    } finally {
      span.setAttr('duration_ms', Math.round(performance.now() - started));
      span.end();
    }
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

  const readResult = () => {
    const state = readMachine.state();
    return state.t === 'ready' ? state.result : undefined;
  };

  const matches = createMemo(() => {
    const result = readResult();
    const shown = options.isHitShown;
    const hydrated = result?.hits.filter((hit) => !shown || shown(hit));
    return mergeFindHits(loadedHits(), hydrated);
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
        let paging = false;
        onCleanup(() => {
          live = false;
          span.end();
        });

        const loadPage = async () => {
          await options.paging?.loadMore(state.hit);
          if (live) dispatch({ t: 'paged' });
        };

        // Reveal the row once it is loaded; until then load one page at a
        // time, as scrolling to the end of the list would.
        createEffect(() => {
          const index = rowIndexByKey().get(state.hit.key);
          if (index !== undefined) {
            untrack(() => options.scrollToIndex(index));
            span.setAttr('find.revealed', true);
            dispatch({ t: 'done' });
            return;
          }
          if (paging) return;
          if (!untrack(() => options.paging?.hasMore(state.hit))) {
            span.setAttr('find.revealed', false);
            dispatch({ t: 'done' });
            return;
          }
          paging = true;
          fireAndForget(loadPage(), 'list-find.page');
        });
      }),
      // Past the last loaded match of a find over the loaded rows only: load
      // the list's next page until a new match shows, or wrap to the first
      // match once the list has no more.
      extending: solidScope((state, dispatch) => {
        let live = true;
        let paging = false;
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
          if (paging) return;
          if (!untrack(() => options.paging?.hasMore(NEXT_PAGE))) {
            dispatch({ t: 'done' });
            if (found.length > 0) untrack(() => jumpTo(0));
            return;
          }
          paging = true;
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

  const jumpTo = (index: number) => {
    const hit = matches()[index];
    if (!hit) return;
    setActiveKey(hit.key);
    jumpMachine.dispatch({ t: 'jump', hit });
  };

  // A find over the loaded rows only can still reach matches in the pages
  // below them, as scrolling would load them.
  const canExtend = () =>
    inLoadedRowsOnly() && (options.paging?.hasMore(NEXT_PAGE) ?? false);

  const next = () => {
    const count = matches().length;
    const current = activeIndex();
    if ((count === 0 || current === count) && canExtend()) {
      jumpMachine.dispatch({ t: 'extend', from: count });
      return;
    }
    if (count === 0) return;
    if (current === 0) jumpTo(firstJumpIndex());
    else jumpTo(current % count);
  };

  const previous = () => {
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

  const close = () => {
    batch(() => {
      setIsOpen(false);
      setQueryValue('');
      setActiveKey(undefined);
    });
    readMachine.dispatch({ t: 'close' });
    jumpMachine.dispatch({ t: 'cancel' });
    options.reader?.reset?.();
    focus.giveBack();
  };

  const inLoadedRowsOnly = () => {
    if (!term()) return false;
    const state = readMachine.state();
    if (state.t === 'failed') return true;
    if (state.t !== 'ready') return false;
    const result = state.result;
    return (
      !result || result.loadedOnlyKinds.length > 0 || result.truncated === true
    );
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
    // Typing applies at once; Enter always steps.
    hasUnsubmittedChanges: () => false,
    isPending: () => readMachine.state().t === 'reading',
    resultsCount: () => matches().length,
    canNext: () => matches().length > 0 || canExtend(),
    canPrevious: () => matches().length > 0,
    open,
    close,
    submit: next,
    next,
    previous,
    setInputEl: (el) => setInputEl(el),
    matchCount: () => matches().length,
    isReading: () => readMachine.state().t === 'reading',
    source: () => readResult()?.source,
    inLoadedRowsOnly,
    canSearchInList: () => options.searchInList !== undefined,
    searchInList,
  };
}
