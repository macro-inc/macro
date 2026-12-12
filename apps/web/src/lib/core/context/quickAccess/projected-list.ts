import { fireAndForget } from '@core/util/fireAndForget';
import { matchesTokenRuns } from '@core/util/string';
import type {
  CacheHost,
  SearchCursor,
  SearchDocumentWire,
} from '@graphql-cache/index';
import {
  type CacheResponseErrorCode,
  type CacheSearchTokenMatch,
  isCacheResponseErrorCode,
  isOwnerEpochLostError,
  isOwnerHandoffBlockedError,
} from '@graphql-cache/protocol';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import {
  type CacheErrorCode,
  classifyCacheError,
} from '@graphql-cache/telemetry';
import { Telemetry } from '@macro-inc/observability';
import { type Result, ResultAsync } from 'neverthrow';
import {
  type Accessor,
  createEffect,
  createSignal,
  onCleanup,
  untrack,
} from 'solid-js';
import type { Bucket } from './types';
import { keepUnchangedRows } from './unchanged-rows';

// Only these buckets can be materialized from cache hits. Other Quick Access
// sources (such as sessions) are merged locally. Personal contacts use their
// separate bounded, context-ranked window rather than this generic projection.
const PROJECTED_BUCKETS: ReadonlySet<Bucket> = new Set([
  'document',
  'note',
  'task',
  'snippet',
  'skill',
  'chat',
  'project',
  'email',
  'channel',
  'dm',
  'crm_company',
  'crm_contact',
  'initiative',
]);
const BROWSE_PAGE_SIZE = 50;
const SEARCH_LIMIT = 500;
/** Maximum cache pages inspected by one initial browse or load-more action. */
export const MAX_BROWSE_PAGES_PER_LOAD = 4;
/**
 * How long a search the cache has not answered keeps reporting as pending.
 * It outlasts the host's own wait for an owner change (its one-second read
 * budget plus the read timeout a held search gets), so a search the host gave
 * up on stops by then and an owner change that never completes still ends.
 */
export const UNANSWERED_SEARCH_LIMIT_MS = 12_000;

/** A page's rows to list at once and, when a slower read decides others,
 * all of the page's rows in rank order once it answers. `pendingIds` are the
 * rows that answer may add: one already shown stays until it answers. */
export type MaterializedPage<T> = {
  rows: T[];
  complete?: Promise<T[]>;
  pendingIds?: readonly string[];
};

type PageCompletion<T> = { index: number; rows: ResultAsync<T[], unknown> };

/** `rows`, with each shown row a pending answer may list again kept before
 * the row that followed it on screen, so replaying a search or narrowing
 * its query does not drop a row only to add it back. */
function keepPendingRows<T extends { id: string }>(
  shown: readonly T[],
  rows: T[],
  pendingIds: ReadonlySet<string>
): T[] {
  if (!pendingIds.size) return rows;
  const listed = new Set(rows.map((row) => row.id));
  const before = new Map<string, T[]>();
  let waiting: T[] = [];
  for (const row of shown) {
    if (listed.has(row.id)) {
      if (waiting.length) before.set(row.id, waiting);
      waiting = [];
    } else if (pendingIds.has(row.id)) waiting.push(row);
  }
  if (!before.size && !waiting.length) return rows;
  return [
    ...rows.flatMap((row) => [...(before.get(row.id) ?? []), row]),
    ...waiting,
  ];
}

/** The listed rows of a window: earlier rows first, a duplicate keeping its
 * first place and its latest value. */
function mergeRows<T extends { id: string }>(
  previous: readonly T[],
  pages: readonly T[][]
): T[] {
  const merged = new Map(previous.map((item) => [item.id, item]));
  for (const rows of pages) {
    for (const item of rows) merged.set(item.id, item);
  }
  return [...merged.values()];
}

async function settleCompletions<T>(
  completions: readonly PageCompletion<T>[]
): Promise<{ index: number; rows: Result<T[], unknown> }[]> {
  return Promise.all(
    completions.map(async ({ index, rows }) => ({ index, rows: await rows }))
  );
}

type Request = {
  generation: string;
  buckets: Bucket[];
  query: string;
  pages: number;
  cursor?: SearchCursor;
  busy: boolean;
  refreshPending: boolean;
  answered: boolean;
  awaitingEngine: boolean;
  /** Tells the host to stop holding this search once another replaces it. */
  superseded: AbortController;
  giveUpTimer?: ReturnType<typeof setTimeout>;
};

/** A bounded name for why a search failed; its message never leaves. The
 * cache's own rejection code wins over the message, which for an owner
 * change says "timeout" without being the read timeout. */
function searchFailureKind(
  error: unknown
): CacheResponseErrorCode | CacheErrorCode {
  if (
    error instanceof Error &&
    'errorCode' in error &&
    isCacheResponseErrorCode(error.errorCode)
  )
    return error.errorCode;
  return classifyCacheError(error);
}

function isRefusedFirstAnswer(request: Request, error: unknown): boolean {
  // Either way the cache was changing owner and a replacement engine follows.
  const ownerChanging =
    isOwnerHandoffBlockedError(error) || isOwnerEpochLostError(error);
  return !request.answered && ownerChanging;
}

/** Someone is waiting on the rows of a typed search, so their reads run
 * with it rather than behind the lists already on screen. */
export function searchRowHost(
  host: Pick<CacheHost, 'readRecordsByKeys'>,
  query: string
): Pick<CacheHost, 'readRecordsByKeys'> {
  if (!query) return host;
  return {
    readRecordsByKeys: (args) =>
      host.readRecordsByKeys({ ...args, priority: 'typed-search' }),
  };
}

/** A paginated, cache-only search. Refreshes replay the loaded browse window
 * rather than shrinking a scrolled list back to its first page. */
export function createProjectedList<T extends { id: string }>(options: {
  host: Pick<CacheHost, 'search'> &
    Partial<Pick<CacheHost, 'onCacheGenerationChanged' | 'onOwnerReady'>>;
  /** A reactive getter can change the allowed buckets as feature flags load. */
  buckets: readonly Bucket[];
  revision: Accessor<number>;
  searchTerm?: Accessor<string>;
  /** How the cache matches each typed word; its default when omitted. */
  tokenMatch?: CacheSearchTokenMatch;
  enabled?: Accessor<boolean>;
  /** Visible fallback rows; duplicates do not grow the combined menu. */
  existingItems?: Accessor<readonly T[]>;
  /** Snapshot of source availability; reading it must not trigger a new request. */
  sourceAttributes?: Accessor<Record<string, number>>;
  /** Keep already-materialized matches visible while a new query is pending. */
  filterPreviousItems?: (items: T[], query: string) => T[];
  /** `query` is the typed text the documents answer; empty when browsing.
   * `signal` aborts once another query supersedes this one. A page that
   * returns `complete` lists its `rows` first and stays busy until it
   * answers, keeping a shown row among its `pendingIds` until then; a
   * superseded query drops that answer. */
  materialize: (
    documents: SearchDocumentWire[],
    query: string,
    signal: AbortSignal
  ) => Promise<T[] | MaterializedPage<T>>;
}) {
  const buckets = () => {
    const requested = options.buckets;
    return requested.length === 0
      ? [...PROJECTED_BUCKETS]
      : requested.filter((bucket) => PROJECTED_BUCKETS.has(bucket));
  };
  const [items, setItems] = createSignal<T[]>([]);
  const [hasMore, setHasMore] = createSignal(false);
  const [loading, setLoading] = createSignal<'idle' | 'initial' | 'more'>(
    untrack(() =>
      options.enabled?.() !== false && buckets().length > 0 ? 'initial' : 'idle'
    )
  );
  const [error, setError] = createSignal<unknown>();
  // True from a new query or bucket set until its first answer, unlike
  // `loading`, which also covers replays of a window already on screen.
  const [searching, setSearching] = createSignal(
    untrack(loading) === 'initial'
  );
  let current: Request | undefined;
  let engineReplacements = 0;
  const retire = (request: Request | undefined) => {
    request?.superseded.abort();
    clearTimeout(request?.giveUpTimer);
  };
  onCleanup(() => {
    retire(current);
    current = undefined;
  });

  // The search stays pending and the replacement engine still replays it
  // whenever it arrives; this only stops telling the user that an answer is
  // on its way. It runs from the start of the attempt because a host that is
  // waiting for an owner counts its read timeouts only while the page is shown.
  const stopWaitingAtLimit = (request: Request) => {
    clearTimeout(request.giveUpTimer);
    request.giveUpTimer = setTimeout(() => {
      if (current === request && !request.answered) setSearching(false);
    }, UNANSWERED_SEARCH_LIMIT_MS);
  };

  // Another query replaced this one, or the cache session it read changed.
  const isStale = (request: Request) =>
    current !== request ||
    !cacheSessionGeneration.isCurrent(request.generation);

  const finishRequest = (request: Request) => {
    if (isStale(request)) return;
    request.busy = false;
    // A read refused while the cache moves between owners is replayed when
    // the replacement engine arrives, so the query is still unanswered.
    if (!request.awaitingEngine) setSearching(false);
    if (request.refreshPending) {
      // Publish the completed window before replaying changes received during
      // search/materialization (or a load-more operation).
      fireAndForget(fetchPages(request, request.pages, false), 'quick-access');
    } else {
      setLoading('idle');
    }
  };

  const fetchPages = async (
    request: Request,
    pageCount: number,
    append: boolean
  ) => {
    request.busy = true;
    request.refreshPending = false;
    setLoading(append ? 'more' : 'initial');
    if (!request.answered) {
      setSearching(true);
      stopWaitingAtLimit(request);
    }
    const previous = append ? untrack(items) : [];
    const merged = new Map(previous.map((item) => [item.id, item]));
    const visibleIds = new Set([
      ...merged.keys(),
      ...(append
        ? untrack(() => options.existingItems?.() ?? []).map((item) => item.id)
        : []),
    ]);
    // Refreshes may replay a window the user already loaded, but never scan
    // beyond that window without the same bounded budget as a new browse.
    const pageBudget = Math.max(pageCount, MAX_BROWSE_PAGES_PER_LOAD);
    let fetchedPages = 0;
    let foundNewRow = false;
    let cursor = append ? request.cursor : undefined;
    let pages = append ? request.pages : 0;
    const replacementsAtStart = engineReplacements;
    let phase: 'search_page' | 'materialize' | 'complete' = 'search_page';
    const pageRows: T[][] = [];
    const completions: PageCompletion<T>[] = [];
    const pendingIds = new Set<string>();
    const span = Telemetry.span('quick_access.search');
    span.setAttr('search.buckets', request.buckets.join(','));
    span.setAttr('search.query_length', request.query.length);
    span.setAttr('search.append', append);
    span.setAttr('search.refresh', !append && request.answered);
    try {
      for (const [key, value] of Object.entries(
        untrack(() => options.sourceAttributes?.() ?? {})
      )) {
        span.setAttr(key, value);
      }
      do {
        phase = 'search_page';
        const page = await span.span(
          'quick_access.search_page',
          async (span) => {
            span.setAttr('search.buckets', request.buckets.join(','));
            span.setAttr('search.query_length', request.query.length);
            const result = await options.host.search(
              {
                profile: 'quick-access-v1',
                buckets: request.buckets,
                query: request.query,
                ...(options.tokenMatch
                  ? { tokenMatch: options.tokenMatch }
                  : {}),
                limit: request.query ? SEARCH_LIMIT : BROWSE_PAGE_SIZE,
                ...(cursor ? { cursor } : {}),
              },
              { signal: request.superseded.signal }
            );
            span.setAttr('search.result_count', result.documents.length);
            if (result.scannedRows !== undefined) {
              span.setAttr('search.scanned_rows', result.scannedRows);
            }
            // A native engine older than `tokenMatch` ignores it and matches
            // the looser way; hold its rows to the list's own rule.
            return options.tokenMatch === 'unbrokenRun' && request.query
              ? {
                  ...result,
                  documents: result.documents.filter((document) =>
                    matchesTokenRuns(document.searchText, request.query)
                  ),
                }
              : result;
          }
        );
        if (isStale(request)) return;
        phase = 'materialize';
        const materialized = await span.span(
          'quick_access.materialize',
          async (span) => {
            span.setAttr('search.result_count', page.documents.length);
            return options.materialize(
              page.documents,
              request.query,
              request.superseded.signal
            );
          }
        );
        const {
          rows,
          complete,
          pendingIds: mayAdd = [],
        }: MaterializedPage<T> = Array.isArray(materialized)
          ? { rows: materialized }
          : materialized;
        // Handled from here, so a superseded page's late answer never rejects
        // unobserved.
        if (complete) {
          completions.push({
            index: pageRows.length,
            rows: ResultAsync.fromPromise(complete, (error) => error),
          });
          for (const id of mayAdd) pendingIds.add(id);
        }
        pageRows.push(rows);
        if (isStale(request)) return;
        for (const item of rows) {
          merged.set(item.id, item);
          if (!visibleIds.has(item.id)) foundNewRow = true;
        }
        cursor = page.nextCursor ?? undefined;
        pages += 1;
        fetchedPages += 1;
        pageCount -= 1;
        // Skip incomplete/duplicate pages only within this action's budget.
        // Retain the continuation even if no visible row was found.
      } while (
        cursor &&
        fetchedPages < pageBudget &&
        (pageCount > 0 || !foundNewRow)
      );
      span.setAttr('search.page_count', fetchedPages);
      span.setAttr('search.materialized_count', merged.size);
      request.cursor = cursor;
      request.pages = pages;
      request.answered = true;
      request.awaitingEngine = false;
      setError(undefined);
      // A page reader waits for a new list after each load-more, even one
      // that found no new row; only a refresh may keep the listed array.
      const rows = [...merged.values()];
      setItems((shown) =>
        append
          ? rows
          : keepUnchangedRows(shown, keepPendingRows(shown, rows, pendingIds))
      );
      setHasMore(cursor !== undefined);
      if (completions.length === 0) return;

      // The query is answered; the rows a slower read decides join later.
      setSearching(false);
      phase = 'complete';
      const completed = await span.span(
        'quick_access.complete_rows',
        async (span) => {
          span.setAttr('search.completion_count', completions.length);
          span.setAttr('search.pending_count', pendingIds.size);
          const settled = await settleCompletions(completions);
          let failed = 0;
          for (const { index, rows } of settled) {
            if (rows.isErr()) failed += 1;
            else pageRows[index] = rows.value;
          }
          const full = mergeRows(previous, pageRows);
          span.setAttr('search.result_count', full.length);
          span.setAttr('search.failed_count', failed);
          // Those pages keep the rows they listed.
          if (failed > 0) span.error('Quick Access late rows failed');
          return full;
        }
      );
      if (isStale(request)) return;
      setItems((shown) => keepUnchangedRows(shown, completed));
    } catch (error) {
      if (isStale(request)) return;
      span.error('Quick Access cache search failed');
      span.setAttr('search.failure_kind', searchFailureKind(error));
      span.setAttr('search.failure_phase', phase);
      request.awaitingEngine = isRefusedFirstAnswer(request, error);
      setError(error);
      // Rows and their continuation are a committed window. A failed replay
      // (or append) must leave both intact so normal pagination can retry.
      // The mentions page loader guards automatic retries at the same frontier.
      setHasMore(request.cursor !== undefined);
      console.warn('Quick Access cache search failed', error);
    } finally {
      span.setAttr(
        'search.engine_restarted',
        engineReplacements !== replacementsAtStart
      );
      span.end();
      finishRequest(request);
    }
  };

  // Nothing else replays a refused first answer: cache-change refreshes only
  // follow a write, and the menu would list no documents until one happened.
  const stopWatchingEngine = options.host.onCacheGenerationChanged?.(() => {
    engineReplacements += 1;
    // The host reports the replacement before it starts reinitializing, so
    // read after the notification returns.
    queueMicrotask(() => {
      const request = current;
      if (!request?.awaitingEngine) return;

      if (request.busy) request.refreshPending = true;
      else
        fireAndForget(
          fetchPages(request, request.pages, false),
          'quick-access'
        );
    });
  });
  onCleanup(() => stopWatchingEngine?.());

  // A first answer can also end while a slow first owner is still starting, or
  // while the owner stays the same.
  const stopWatchingOwner = options.host.onOwnerReady?.(() => {
    queueMicrotask(() => {
      const request = current;
      if (!request || request.answered || request.busy) return;

      fireAndForget(fetchPages(request, request.pages, false), 'quick-access');
    });
  });
  onCleanup(() => stopWatchingOwner?.());

  createEffect(() => {
    options.revision();
    const query = options.searchTerm?.().trim() ?? '';
    const activeBuckets = buckets();
    const { epoch, paused } = cacheSessionGeneration.state();
    const enabled =
      !paused && options.enabled?.() !== false && activeBuckets.length > 0;
    const previous = current;
    if (
      enabled &&
      previous !== undefined &&
      cacheSessionGeneration.isCurrent(previous.generation) &&
      previous.query === query &&
      previous.buckets.length === activeBuckets.length &&
      previous.buckets.every((bucket, index) => bucket === activeBuckets[index])
    ) {
      // A cache revision is not a new search. Replacing an in-flight request
      // here starves results when hydration is faster than cache reads.
      if (previous.busy) previous.refreshPending = true;
      else
        fireAndForget(
          fetchPages(previous, previous.pages, false),
          'quick-access'
        );
      return;
    }

    // Genuine query/bucket changes, disabling, and disposal still fence off
    // obsolete responses and their queued refreshes.
    retire(previous);
    current = undefined;
    setError(undefined);
    setHasMore(false);
    const sameBuckets =
      previous !== undefined &&
      cacheSessionGeneration.isCurrent(previous.generation) &&
      previous.buckets.length === activeBuckets.length &&
      previous.buckets.every(
        (bucket, index) => bucket === activeBuckets[index]
      );
    setItems(
      enabled && sameBuckets
        ? (options.filterPreviousItems?.(untrack(items), query) ?? [])
        : []
    );
    setSearching(enabled);
    if (!enabled) {
      setLoading('idle');
      return;
    }
    const request: Request = {
      generation: epoch,
      buckets: activeBuckets,
      query,
      pages: 1,
      busy: false,
      refreshPending: false,
      answered: false,
      awaitingEngine: false,
      superseded: new AbortController(),
    };
    current = request;
    fireAndForget(fetchPages(request, request.pages, false), 'quick-access');
  });

  return {
    items,
    error,
    hasMore,
    isLoading: () => loading() === 'initial',
    isSearching: searching,
    isLoadingMore: () => loading() === 'more',
    loadMore: async () => {
      const request = current;
      if (!request || request.busy || !request.cursor) return;
      await fetchPages(request, 1, true);
    },
  };
}
