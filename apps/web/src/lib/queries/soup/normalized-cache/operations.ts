import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import type { UnifiedSearchResponseItem } from '@service-search/generated/models';
import type { InfiniteData, QueryKey } from '@tanstack/solid-query';
import { match } from 'ts-pattern';
import { queryClient } from '../../client';
import { refreshActiveGraphqlSoupQueries } from '../graphql/active-queries';
import {
  canInsertIntoSoupFeeds,
  insertIntoMissingSoupFeeds,
} from '../graphql/feed-inserts';
import { soupInputSortsBy } from '../graphql/input-readers';
import { admitsCreatedEntity } from '../graphql/mail-list-revalidation';
import { soupKeys } from '../keys';
import { raiseNotifiedFloor } from './notified-floor';
import { ownTouchStamp } from './own-touch';
import type { SoupEntityTag, SoupTransaction } from './types';

type SoupSearchInfiniteData = InfiniteData<
  { results: UnifiedSearchResponseItem[] },
  unknown
>;

/**
 * Stamp the viewer's own touch on an entity so the touched_by_me (Recent)
 * order moves it to the top immediately, ahead of the activity consumer. Call
 * it only from mutations whose server side records an activity — see the
 * allowlist rule in `own-touch.ts`. GraphQL Soup lists read the stamp as a
 * floor until the server's value catches up.
 */
export function bumpSoupEntityTouchedAt(entityId: string): void {
  ownTouchStamp(entityId);
}

/**
 * Record a freshly delivered notification's time as its entity's floor (see
 * `notified-floor.ts`), so the inbox's notified_at order moves the row up
 * without waiting for a read, and a notified page that was in flight when the
 * notification landed cannot overwrite it with the previous stamp.
 */
export function bumpSoupEntityNotifiedAt(
  entityId: string,
  notifiedAt: string
): void {
  raiseNotifiedFloor(entityId, notifiedAt);
}

/** Mark stale soup queries whose query key references any of the given ids (e.g. project-scoped views). */
export function invalidateSoupQueriesReferencing(ids: string[]): void {
  if (ids.length === 0) return;
  queryClient.invalidateQueries({
    queryKey: ['soup'],
    predicate: (query) => {
      const serialized = JSON.stringify(query.queryKey);
      return ids.some((id) => serialized.includes(id));
    },
  });
}

/** Mark the TanStack Soup lists (recently viewed) stale. GraphQL Soup lists
 * follow the normalized cache and are not affected. */
export function invalidateAllSoup(): void {
  queryClient.invalidateQueries({
    queryKey: soupKeys.recentlyViewed._def,
  });
}

export function removeSearchEntities(
  entityIds: Set<string>,
  matches?: (item: UnifiedSearchResponseItem, id: string) => boolean
): SoupTransaction {
  queryClient.cancelQueries({ queryKey: soupKeys.search._def });

  const previous = queryClient.getQueriesData<SoupSearchInfiniteData>({
    queryKey: soupKeys.search._def,
  });

  dropSearchEntities(entityIds, matches);

  return {
    rollback: () => {
      for (const [key, data] of previous) {
        queryClient.setQueryData(key, data);
      }
    },
  };
}

/**
 * Removes entities from the cached search results under `queryKey` (every
 * search by default). Unlike `removeSearchEntities`, searches in flight keep
 * running: a deletion the server already made has no optimistic state for
 * them to overwrite. A search with nothing to remove is left as it is, so it
 * keeps its age and any pending invalidation.
 */
export function dropSearchEntities(
  entityIds: Set<string>,
  matches?: (item: UnifiedSearchResponseItem, id: string) => boolean,
  queryKey: QueryKey = soupKeys.search._def
): void {
  queryClient.setQueriesData<SoupSearchInfiniteData>({ queryKey }, (prev) => {
    if (!prev) return undefined;

    let changed = false;
    const pages = prev.pages.map((page) => {
      const results = page.results.filter((result) => {
        const id = getSearchResultId(result);
        return (
          !entityIds.has(id) || (matches !== undefined && !matches(result, id))
        );
      });
      if (results.length === page.results.length) return page;

      changed = true;
      return { ...page, results };
    });

    return changed ? { ...prev, pages } : undefined;
  });
}

/**
 * Removes entities from every cached search now, and from each search still
 * loading again once it has loaded: its response may have been read before
 * they went, and a next page is joined to the pages the search held when it
 * started. Unlike `removeSearchEntities`, it cancels no search.
 */
export function dropSearchEntitiesNowAndWhenLoaded(
  entityIds: Set<string>,
  matches?: (item: UnifiedSearchResponseItem, id: string) => boolean
): void {
  dropSearchEntities(entityIds, matches);
  whenLoadingSearchesLand((queryKey) =>
    dropSearchEntities(entityIds, matches, queryKey)
  );
}

/**
 * Calls `landed` with each search loading now once it has loaded. Returns a
 * function that stops waiting for the ones still loading.
 */
function whenLoadingSearchesLand(
  landed: (queryKey: QueryKey) => void
): () => void {
  const cache = queryClient.getQueryCache();
  const loading = new Set(
    cache
      .findAll({
        queryKey: soupKeys.search._def,
        predicate: (query) => query.state.fetchStatus !== 'idle',
      })
      .map((query) => query.queryHash)
  );
  if (loading.size === 0) return () => {};

  const stop = cache.subscribe((event) => {
    const { query } = event;
    if (!loading.has(query.queryHash)) return;

    if (event.type === 'removed') {
      loading.delete(query.queryHash);
    } else if (query.state.fetchStatus === 'idle') {
      loading.delete(query.queryHash);
      landed(query.queryKey);
    }

    if (loading.size === 0) stop();
  });
  return stop;
}

type SearchEntityRestorePoint = {
  /** Puts each held result its search has lost since back where it was. */
  restore: () => void;
  /** Reads again the searches that held the results. */
  refresh: () => void;
};

/**
 * Where entities of one type sit in the cached search results now. A deletion
 * the server pushes drops them from every cached search
 * (`dropDeletedSearchResults`), and restoring them pushes nothing a search
 * keeps, so whoever restores them puts them back with `restore`.
 */
export function searchEntityRestorePoint(
  entityIds: ReadonlySet<string>,
  type: UnifiedSearchResponseItem['type'],
  queryKey: QueryKey = soupKeys.search._def
): SearchEntityRestorePoint {
  const held = queryClient
    .getQueriesData<SoupSearchInfiniteData>({ queryKey })
    .flatMap(([queryKey, data]) => {
      const results = (data?.pages ?? []).flatMap((page, pageIndex) =>
        page.results.flatMap((result, index) => {
          const id = getSearchResultId(result);
          return result.type === type && entityIds.has(id)
            ? [{ id, pageIndex, index, result }]
            : [];
        })
      );
      return results.length > 0 ? [{ queryKey, results }] : [];
    });

  return {
    restore: () => {
      for (const { queryKey, results } of held) {
        queryClient.setQueryData<SoupSearchInfiniteData>(queryKey, (prev) => {
          if (!prev || prev.pages.length === 0) return prev;
          const listed = new Set(
            prev.pages.flatMap((page) =>
              page.results.flatMap((result) =>
                result.type === type ? [getSearchResultId(result)] : []
              )
            )
          );
          const lost = results.filter(({ id }) => !listed.has(id));
          if (lost.length === 0) return prev;

          const pages = [...prev.pages];
          // In list order, so each one goes back after the ones before it.
          for (const { pageIndex, index, result } of lost) {
            const at = Math.min(pageIndex, pages.length - 1);
            const pageResults = [...pages[at].results];
            pageResults.splice(Math.min(index, pageResults.length), 0, result);
            pages[at] = { ...pages[at], results: pageResults };
          }
          return { ...prev, pages };
        });
      }
    },
    refresh: () => {
      for (const { queryKey } of held) {
        fireAndForget(
          queryClient.invalidateQueries({ queryKey, exact: true }),
          'soup-normalized-cache'
        );
      }
    },
  };
}

/**
 * Takes entities of one type out of every cached search now, and out of each
 * search still loading once it lands, for a change the server has yet to make.
 * Its `restore` stops taking them and puts each one back as the search last
 * held it.
 */
export function hideSearchEntities(
  entityIds: ReadonlySet<string>,
  type: UnifiedSearchResponseItem['type']
): SearchEntityRestorePoint {
  const ids = new Set(entityIds);
  const matches = (item: UnifiedSearchResponseItem) => item.type === type;
  const points = [searchEntityRestorePoint(ids, type)];
  dropSearchEntities(ids, matches);
  const stop = whenLoadingSearchesLand((queryKey) => {
    points.push(searchEntityRestorePoint(ids, type, queryKey));
    dropSearchEntities(ids, matches, queryKey);
  });

  return {
    restore: () => {
      stop();
      // Newest first: a search that landed later holds the newer copy.
      for (const point of [...points].reverse()) point.restore();
    },
    refresh: () => {
      for (const point of points) point.refresh();
    },
  };
}

/** What a write tells the Soup lists about the entity it wrote. */
export type SoupEntityWrite =
  | { ownTouch: true; refreshGraphql?: boolean }
  | { ownTouch?: boolean; refreshGraphql: true };

/**
 * Bring the mounted GraphQL Soup lists up to date after a write to one entity.
 *
 * `ownTouch` marks the write as the viewer's own (e.g. entity creation): the
 * entity is stamped with an optimistic `touched_at`, and the touched feeds
 * take its row from one by-id read, ordered by that floor until their next
 * page lists it. The insert reads again the touched feeds it cannot reach
 * (grouped lists, lists that cannot show the row) and, when the row cannot be
 * read, the ones it would have reached. An entity no by-id read covers, or a
 * session without the cache, reads those feeds again instead.
 *
 * `refreshGraphql` network-refreshes the mounted GraphQL Soup lists that could
 * admit a created entity, so creation callers request it.
 */
export function refetchSoupEntity(
  entityId: string,
  entityType: SoupEntityTag,
  options: SoupEntityWrite
): void {
  // Team notifications hydrate through their inbox feed.
  if (entityType === 'team') return;

  const inserts =
    options.ownTouch === true && canInsertIntoSoupFeeds(entityType);
  if (options.ownTouch) ownTouchStamp(entityId);
  if (inserts) {
    fireAndForget(
      insertIntoMissingSoupFeeds(entityType, entityId, 'touched_by_me', {
        refresh: options.refreshGraphql === true,
        context: Telemetry.captureContext(),
      }),
      'soup-normalized-cache'
    );
  }
  if (options.refreshGraphql) {
    // Spam and Trash never admit a created entity; a touched feed the insert
    // reached needs no read either.
    fireAndForget(
      refreshActiveGraphqlSoupQueries({
        where: (input) =>
          admitsCreatedEntity(input) &&
          !(inserts && soupInputSortsBy(input, 'touched_by_me')),
      }),
      'soup-normalized-cache'
    );
  }
}

async function updateRecentlyViewedItemLazily(
  itemId: string,
  viewedAt: string
): Promise<void> {
  // Lazy import to break circular dependency
  const { updateRecentlyViewedItem } = await import('../recently-viewed');
  updateRecentlyViewedItem(itemId, viewedAt);
}

/** Optimistically move an item to the top of the recently viewed list. */
export function optimisticUpdateSoupItemViewedAt(itemId: string) {
  const now = new Date().toISOString();

  updateRecentlyViewedItemLazily(itemId, now).catch((error) =>
    Telemetry.error(error, { surface: 'soup-normalized-cache' })
  );
}

/** @private */
function getSearchResultId(result: UnifiedSearchResponseItem): string {
  return match(result)
    .with({ type: 'document' }, (r) => r.document_id)
    .with({ type: 'chat' }, (r) => r.chat_id)
    .with({ type: 'channel' }, (r) => r.channel_id)
    .with({ type: 'channelMessage' }, (r) => `${r.channel_id}:${r.message_id}`)
    .with({ type: 'email' }, (r) => r.thread_id)
    .with({ type: 'project' }, (r) => r.id)
    .with({ type: 'call' }, (r) => r.call_id)
    .with({ type: 'company' }, (r) => r.id)
    .with({ type: 'calendarEvent' }, (r) => r.id)
    .with({ type: 'agentSession' }, (r) => r.id)
    .exhaustive(() => '');
}
