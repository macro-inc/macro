import {
  clause,
  compileGraphqlClause,
  confine,
  graphqlFiltersFromFacetTrees,
} from '@app/features/soup/filters';
import { useSoupItemsQuery } from '@queries/soup/items';
import type { Favorite } from '@service-storage/generated/schemas/favorite';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import { keyArray } from '@solid-primitives/keyed';
import { type Accessor, createMemo } from 'solid-js';

// Keep the exact-ID OR tree below the GraphQL filter depth limit. The favorites
// service caps the collection, so batching does not grow with conversation history.
const FAVORITE_BATCH_SIZE = 20;

type FavoriteBatch = { key: string; favorites: Favorite[] };

/** Hydrate only saved identities, never scan or paginate conversation history. */
// Soup checks viewer access, including explicitly named shared and hidden sessions.
// Keep only exact IDs so hydration does not scan the owner's recent history.
export function favoriteConversationsQuery(
  favorites: readonly Favorite[]
): SoupInitialInput {
  const chats = favorites.filter((favorite) => favorite.entityType === 'chat');
  const sessions = favorites.filter(
    (favorite) => favorite.entityType === 'agent_session'
  );
  return {
    expand: true,
    sortMethod: 'UPDATED_AT',
    limit: FAVORITE_BATCH_SIZE,
    filters: graphqlFiltersFromFacetTrees(
      compileGraphqlClause(
        confine({
          ...(chats.length > 0
            ? {
                cf: clause.or(
                  ...chats.map((favorite) =>
                    clause.eq('chatId', favorite.entityId)
                  )
                ),
              }
            : {}),
          ...(sessions.length > 0
            ? {
                asf: clause.and(
                  clause.eq('includeAgentSessions', true),
                  clause.or(
                    ...sessions.map((favorite) =>
                      clause.eq('agentSessionId', favorite.entityId)
                    )
                  )
                ),
              }
            : {}),
        })
      )
    ),
  };
}

/** Each bounded batch keeps its shared Soup observer while favorites change. */
export function createFavoriteConversationsSource(
  favorites: Accessor<readonly Favorite[]>,
  ownerId: Accessor<string | undefined>
) {
  const batches = createMemo(() => {
    const owner = ownerId();
    if (!owner) return [];
    // Display reordering must not change hydration membership or requests.
    const saved = favorites()
      .filter(
        (favorite) =>
          favorite.entityType === 'chat' ||
          favorite.entityType === 'agent_session'
      )
      .toSorted((left, right) =>
        `${left.entityType}:${left.entityId}`.localeCompare(
          `${right.entityType}:${right.entityId}`
        )
      );
    const result: FavoriteBatch[] = [];
    for (let start = 0; start < saved.length; start += FAVORITE_BATCH_SIZE) {
      result.push({
        key: `${owner}:${start}`,
        favorites: saved.slice(start, start + FAVORITE_BATCH_SIZE),
      });
    }
    return result;
  });
  const queries = keyArray(
    batches,
    (batch) => batch.key,
    (batch) =>
      useSoupItemsQuery(
        () => favoriteConversationsQuery(batch().favorites),
        () => ({ keepPreviousData: true })
      )
  );
  return {
    entities: () =>
      queries().flatMap((query) =>
        query.isPending ? [] : (query.data?.entities ?? [])
      ),
    loading: () => queries().some((query) => query.isPending),
    error: () =>
      queries().some((query) => Boolean(query.error || query.fetchError)),
    retry: () => Promise.all(queries().map((query) => query.refetch())),
  };
}
