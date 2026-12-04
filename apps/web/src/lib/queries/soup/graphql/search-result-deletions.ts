import type { UnifiedSearchResponseItem } from '@service-search/generated/models';
import { emailDeletionConfirmedAfterRestore } from '@service-storage/email-restore-deletions';
import type { SoupUpdatesSubscription } from '@service-storage/graphql/generated/graphql';
import { restoredEmailKeys } from '../../email/trash-visibility';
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
  const restored = restoredEmailKeys();
  const keys = new Set<string>();
  const ids = new Set<string>();
  for (const patch of patches) {
    if (patch.__typename !== 'GraphqlCacheDeletion') continue;
    const key = `${patch.graphqlTypeName}:${patch.entityId}`;
    // A busy cache hands on a Trash's deletion that reached the socket before
    // its Undo after the Undo put the thread back in the searches. One that
    // arrived during the restore was checked against the primary first.
    if (restored.has(key) && !emailDeletionConfirmedAfterRestore(patch))
      continue;
    keys.add(key);
    ids.add(patch.entityId);
  }
  if (ids.size === 0) return;

  const matches: SearchResultMatch = (item, id) =>
    keys.has(soupEntityKey({ type: item.type, id }) ?? '');
  dropSearchEntitiesNowAndWhenLoaded(ids, matches);
}
