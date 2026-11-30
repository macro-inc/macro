import type { UnifiedSearchResponseItem } from '@service-search/generated/models';
import type { SoupUpdatesSubscription } from '@service-storage/graphql/generated/graphql';
import { queryClient } from '../../client';
import { soupKeys } from '../keys';
import { dropSearchEntities } from '../normalized-cache';
import { soupEntityKey } from './entity-input';

type SoupPatch = SoupUpdatesSubscription['soupUpdates'][number];

type SearchResultMatch = (
  item: UnifiedSearchResponseItem,
  id: string
) => boolean;

/**
 * Search results are cached per query outside the normalized cache, so a
 * deletion pushed for an item trashed or unshared elsewhere would stay in
 * them until the query refetched. They lose it the way the app's own delete
 * removes it, matched by type as well as id.
 */
export function dropDeletedSearchResults(patches: readonly SoupPatch[]): void {
  const keys = new Set<string>();
  const ids = new Set<string>();
  for (const patch of patches) {
    if (patch.__typename !== 'GraphqlCacheDeletion') continue;
    keys.add(`${patch.graphqlTypeName}:${patch.entityId}`);
    ids.add(patch.entityId);
  }
  if (ids.size === 0) return;

  const matches: SearchResultMatch = (item, id) =>
    keys.has(soupEntityKey({ type: item.type, id }) ?? '');
  dropSearchEntities(ids, matches);
  dropAgainWhenLoaded(ids, matches);
}

/**
 * A search still loading when the deletion arrives can bring the item back:
 * its response may have been read before the deletion, and a next page is
 * joined to the pages the search held when it started. Each such search
 * loses the item again once it has loaded.
 */
function dropAgainWhenLoaded(
  ids: Set<string>,
  matches: SearchResultMatch
): void {
  const cache = queryClient.getQueryCache();
  const loading = new Set(
    cache
      .findAll({
        queryKey: soupKeys.search._def,
        predicate: (query) => query.state.fetchStatus !== 'idle',
      })
      .map((query) => query.queryHash)
  );
  if (loading.size === 0) return;

  const stop = cache.subscribe((event) => {
    const { query } = event;
    if (!loading.has(query.queryHash)) return;

    if (event.type === 'removed') {
      loading.delete(query.queryHash);
    } else if (query.state.fetchStatus === 'idle') {
      loading.delete(query.queryHash);
      dropSearchEntities(ids, matches, query.queryKey);
    }

    if (loading.size === 0) stop();
  });
}
