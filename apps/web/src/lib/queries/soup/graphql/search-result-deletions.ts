import type { UnifiedSearchResponseItem } from '@service-search/generated/models';
import { emailDeletionPredatesRestore } from '@service-storage/email-restore-deletions';
import type { SoupUpdatesSubscription } from '@service-storage/graphql/generated/graphql';
import { dropSearchEntitiesNowAndWhenLoaded } from '../normalized-cache';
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
    // A slow cache can hand on a Trash's deletion after the thread's Undo put
    // it back in the searches.
    if (
      patch.graphqlTypeName === 'GraphqlSoupEmailThread' &&
      emailDeletionPredatesRestore(patch, patch.entityId)
    )
      continue;
    keys.add(`${patch.graphqlTypeName}:${patch.entityId}`);
    ids.add(patch.entityId);
  }
  if (ids.size === 0) return;

  const matches: SearchResultMatch = (item, id) =>
    keys.has(soupEntityKey({ type: item.type, id }) ?? '');
  dropSearchEntitiesNowAndWhenLoaded(ids, matches);
}
