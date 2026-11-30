import type { SoupUpdatesSubscription } from '@service-storage/graphql/generated/graphql';
import { dropSearchEntities } from '../normalized-cache';
import { soupEntityKey } from './entity-input';

type SoupPatch = SoupUpdatesSubscription['soupUpdates'][number];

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

  dropSearchEntities(ids, (item, id) =>
    keys.has(soupEntityKey({ type: item.type, id }) ?? '')
  );
}
