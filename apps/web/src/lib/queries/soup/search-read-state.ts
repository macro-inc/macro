import { arrayEquals } from '@core/util/compareUtils';
import { fireAndForget } from '@core/util/fireAndForget';
import type { EntityData } from '@entity';
import { Telemetry } from '@macro-inc/observability';
import type { UnifiedSearchResponseItem } from '@service-search/generated/models';
import type {
  InfiniteData,
  QueryClient,
  QueryKey,
} from '@tanstack/solid-query';
import {
  type Accessor,
  createEffect,
  createMemo,
  on,
  onCleanup,
  untrack,
} from 'solid-js';
import {
  readRecordsByKeys,
  selectRecords,
} from '../../graphql-cache/exchange/record-selection';
import type { CacheHost } from '../../graphql-cache/host/types';
import { CacheUnavailableError } from '../../graphql-cache/host/worker-host';
import type { RecordReadPriority } from '../../graphql-cache/protocol';
import { MailReadStateFieldsFragmentDoc } from '../../service-clients/service-storage/graphql/generated/graphql';
import { withinReadDeadline } from '../cache-read';
import { subscribeToVisibleCacheChanges } from '../subscribe-to-visible-cache-changes';
import { soupEntityKey } from './graphql/entity-input';

/** The read state the normalized cache holds, by email thread id. */
export type SearchReadStates = ReadonlyMap<string, boolean>;

/**
 * The read state the cache held for a search page's threads when the page
 * arrived, by thread id; absent when the cache could not say.
 */
export type ReadStatesAtFetch = Readonly<Record<string, boolean>>;

type PageWithReadStates = { readStatesAtFetch?: ReadStatesAtFetch };

type ReadStateHost = Pick<
  CacheHost,
  'readRecordsByKeys' | 'onCacheChanged' | 'disabled' | 'isReady'
>;

export const NO_SEARCH_READ_STATES: SearchReadStates = new Map();

const readStateSelection = selectRecords(MailReadStateFieldsFragmentDoc);
const EMAIL_BUCKETS = ['email'];
const KEYS_PER_READ = 500;
/** How long a search the server has answered waits on the cache's states. */
const FETCH_READ_DEADLINE_MS = 200;

/**
 * Records the cache's read state of a search page's threads as the page
 * arrives. The search service writes nothing to the cache, so a thread the
 * cache holds an older state of keeps the page's state until the cache's
 * changes.
 */
export async function readStatesAtFetch(
  host: ReadStateHost | undefined,
  results: readonly UnifiedSearchResponseItem[]
): Promise<ReadStatesAtFetch | undefined> {
  if (!host || host.disabled || host.isReady?.() === false) return undefined;
  const ids = results.flatMap((result) =>
    result.type === 'email' ? [result.thread_id] : []
  );
  if (ids.length === 0) return {};
  return await Telemetry.span('search.read_states_at_fetch', async (span) => {
    span.setAttr('search.read_states.threads', ids.length);
    try {
      const states = await withinReadDeadline(
        readThreadStates(host, ids, 'typed-search'),
        FETCH_READ_DEADLINE_MS
      );
      if (states === 'deadline') {
        span.setAttr('search.read_states.outcome', 'deadline');
        return undefined;
      }
      span.setAttr('search.read_states.outcome', 'read');
      span.setAttr('search.read_states.cached', states.size);
      return Object.fromEntries(states);
    } catch (error) {
      // Without a record, the page's rows show any state the cache holds.
      span.setAttr('search.read_states.outcome', 'failed');
      if (!(error instanceof CacheUnavailableError))
        Telemetry.error(error, { surface: 'soup-search-read-state' });
      return undefined;
    }
  });
}

/**
 * A search page shows a thread's read state from when the search ran. Where
 * the cache's state of a thread has changed since, as opening it or marking
 * it unread changes it, the cache's state replaces the page's.
 */
export function withCachedReadStates<T extends EntityData>(
  rows: T[],
  atFetch: ReadStatesAtFetch | undefined,
  states: SearchReadStates
): T[] {
  if (states.size === 0) return rows;
  return rows.map((row) => {
    if (row.type !== 'email' || !('isRead' in row)) return row;
    const isRead = replacingReadState(row.id, row.isRead, atFetch, states);
    return isRead === undefined ? row : { ...row, isRead };
  });
}

/** The cache's state of a listed thread where it replaces its page's. */
function replacingReadState(
  id: string,
  shown: unknown,
  atFetch: ReadStatesAtFetch | undefined,
  states: SearchReadStates
): boolean | undefined {
  const isRead = states.get(id);
  if (isRead === undefined || isRead === shown) return undefined;
  if (atFetch && Object.hasOwn(atFetch, id) && atFetch[id] === isRead)
    return undefined;
  return isRead;
}

type SearchPage = PageWithReadStates & {
  results: readonly UnifiedSearchResponseItem[];
};

/** A search's rows, and the cache's read states they show. */
export type SearchRows<Rows> = {
  /** The rows of the search's pages, with the latest states followed. */
  rows: (pages: readonly SearchPage[]) => Rows;
  /**
   * Follows the cache's latest read states; true when they change the rows
   * last built, which have to be selected again.
   */
  follow: (states: SearchReadStates) => boolean;
};

/**
 * Builds a search's rows from its pages and the cache's read states, and
 * keeps the rows it last built while the pages list the same results and the
 * cache replaces the same rows' states: as the cache confirms the states a
 * page recorded, which it does after every page, or a page drops a record the
 * cache has moved off. solid-query shares no structure between results, so
 * rows built again rebuild every list that shows them.
 */
export function keepRowsAcrossReadStates<Rows>(
  build: (pages: readonly SearchPage[], states: SearchReadStates) => Rows
): SearchRows<Rows> {
  let states = NO_SEARCH_READ_STATES;
  let built:
    | {
        pages: readonly SearchPage[];
        results: readonly SearchPage['results'][];
        replaced: readonly (boolean | undefined)[];
        rows: Rows;
      }
    | undefined;
  return {
    rows: (pages) => {
      const results = pages.map((page) => page.results);
      const replaced = replacedReadStates(pages, states);
      if (
        built &&
        arrayEquals(built.results, results) &&
        arrayEquals(built.replaced, replaced)
      ) {
        built.pages = pages;
        return built.rows;
      }
      const rows = build(pages, states);
      built = { pages, results, replaced, rows };
      return rows;
    },
    follow: (next) => {
      states = next;
      if (!built) return false;
      return !arrayEquals(
        built.replaced,
        replacedReadStates(built.pages, next)
      );
    },
  };
}

/** Each listed thread's state where the cache's replaces its page's. */
function replacedReadStates(
  pages: readonly SearchPage[],
  states: SearchReadStates
): (boolean | undefined)[] {
  return pages.flatMap((page) =>
    page.results.flatMap((result) =>
      result.type === 'email'
        ? [
            replacingReadState(
              result.thread_id,
              result.is_read,
              page.readStatesAtFetch,
              states
            ),
          ]
        : []
    )
  );
}

/**
 * A search's pages without the fetch-time states the cache has since moved
 * off, or `undefined` when it has moved off none. From then on the cache's
 * state is the row's, even once it returns to the state recorded.
 */
export function forgetChangedReadStates<
  P extends { readStatesAtFetch?: ReadStatesAtFetch },
>(pages: readonly P[], states: SearchReadStates): P[] | undefined {
  let changed = false;
  const next = pages.map((page) => {
    const atFetch = page.readStatesAtFetch;
    if (!atFetch) return page;
    const kept = Object.entries(atFetch).filter(
      ([id, isRead]) =>
        states.get(id) === undefined || states.get(id) === isRead
    );
    if (kept.length === Object.keys(atFetch).length) return page;
    changed = true;
    return { ...page, readStatesAtFetch: Object.fromEntries(kept) };
  });
  return changed ? next : undefined;
}

/**
 * Drops from a search's cached pages each fetch-time state the cache has moved
 * off, and again whenever the pages change: a page that lands later is built
 * from the pages its fetch started from. The write keeps the query's update
 * time, and a query that is invalidated or whose last fetch failed is left to
 * its next fetch, so the write never hides an error. Call it under an owner.
 */
export function forgetMovedReadStates(
  client: QueryClient,
  queryKey: Accessor<QueryKey>,
  dataUpdatedAt: Accessor<number>,
  states: Accessor<SearchReadStates>
): void {
  createEffect(() => {
    const key = queryKey();
    dataUpdatedAt();
    const current = states();
    if (current.size === 0) return;
    const state = client.getQueryState<InfiniteData<PageWithReadStates>>(key);
    if (!state?.data || state.isInvalidated || state.status === 'error') return;
    const pages = forgetChangedReadStates(state.data.pages, current);
    if (!pages) return;
    client.setQueryData<InfiniteData<PageWithReadStates>>(
      key,
      { ...state.data, pages },
      { updatedAt: state.dataUpdatedAt }
    );
  });
}

/**
 * Keeps `setStates` on the cache's read state of the email threads among
 * `entities`, read again on each change to the cache's mail. Call it under an
 * owner.
 */
export function followSearchReadStates(
  host: Accessor<ReadStateHost | undefined>,
  entities: Accessor<readonly EntityData[] | undefined>,
  setStates: (states: SearchReadStates) => void
): void {
  const threadIds = createMemo(
    () =>
      (entities() ?? []).flatMap((entity) =>
        entity.type === 'email' ? [entity.id] : []
      ),
    [],
    { equals: arrayEquals }
  );
  const source = createMemo(() =>
    threadIds().length > 0 ? host() : undefined
  );

  createEffect(() => {
    const current = source();
    if (!current) return;
    let shown = NO_SEARCH_READ_STATES;
    let latest = 0;
    const show = (states: SearchReadStates) => {
      if (sameReadStates(states, shown)) return;
      shown = states;
      setStates(states);
    };
    const refresh = async () => {
      const run = ++latest;
      const ids = untrack(threadIds);
      let states = NO_SEARCH_READ_STATES;
      try {
        if (!current.disabled) states = await readThreadStates(current, ids);
      } catch (error) {
        if (run !== latest) return;
        // Other failures keep the states last read until the next change.
        if (!(error instanceof CacheUnavailableError)) throw error;
        show(NO_SEARCH_READ_STATES);
        return;
      }
      if (run === latest) show(states);
    };

    createEffect(
      on(threadIds, () => fireAndForget(refresh(), 'soup-search-read-state'))
    );
    onCleanup(
      subscribeToVisibleCacheChanges(current, refresh, {
        searchBuckets: () => EMAIL_BUCKETS,
      })
    );
    onCleanup(() => {
      latest += 1;
      show(NO_SEARCH_READ_STATES);
    });
  });
}

async function readThreadStates(
  host: Pick<CacheHost, 'readRecordsByKeys'>,
  ids: readonly string[],
  priority?: RecordReadPriority
): Promise<Map<string, boolean>> {
  const idsByKey = new Map(
    ids.flatMap((id) => {
      const key = soupEntityKey({ type: 'email', id });
      return key ? [[key, id] as const] : [];
    })
  );
  const keys = [...idsByKey.keys()];
  const states = new Map<string, boolean>();
  for (let offset = 0; offset < keys.length; offset += KEYS_PER_READ) {
    const { records } = await readRecordsByKeys<{ isRead?: boolean }>(
      host,
      readStateSelection,
      keys.slice(offset, offset + KEYS_PER_READ),
      priority ? { priority } : {}
    );
    for (const { recordKey, record } of records) {
      const id = idsByKey.get(recordKey);
      if (id !== undefined && typeof record.isRead === 'boolean')
        states.set(id, record.isRead);
    }
  }
  return states;
}

function sameReadStates(a: SearchReadStates, b: SearchReadStates): boolean {
  if (a.size !== b.size) return false;
  for (const [id, isRead] of a) if (b.get(id) !== isRead) return false;
  return true;
}
