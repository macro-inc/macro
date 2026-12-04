import { useFavoritesData } from '@queries/favorites/favorites';
import { createMemo } from 'solid-js';
import { favoriteConversationIdentity } from '../core/conversation-list';

/** The user's favorited chats and agent sessions, as `type:id` identities. */
export function useFavoriteConversationIdentities() {
  const favorites = useFavoritesData({ entityType: ['chat', 'agent_session'] });
  return createMemo<ReadonlySet<string>>(
    () =>
      new Set(
        favorites()?.favorites.map((favorite) =>
          favoriteConversationIdentity({
            type: favorite.entityType,
            id: favorite.entityId,
          })
        ) ?? []
      )
  );
}
