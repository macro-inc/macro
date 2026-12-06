import {
  defineQueryFilters,
  soupInputFromQuery,
} from '@app/features/next-soup/filters/filter-store';
import type { SoupItemsQueryOptions } from '@queries/soup/items';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';

/**
 * One document, for its owner and timestamps. Sorted by update time so the
 * GraphQL list can answer from the local cache before the network.
 */
export function documentMetadataSoupInput(
  documentId: string
): SoupInitialInput {
  return soupInputFromQuery(
    defineQueryFilters({ include: { documentId: [documentId] } }),
    { limit: 1, sort: { method: 'UPDATED_AT' } }
  ).initial;
}

/** The hover card shows no unread state; the cache may answer before the network. */
export function documentMetadataOptions(
  documentId: string
): SoupItemsQueryOptions {
  return {
    ignoresNotifications: true,
    staleTime: 60_000,
    graphqlCacheFirstEntities: [
      { entityType: 'DOCUMENT', entityId: documentId },
    ],
  };
}
