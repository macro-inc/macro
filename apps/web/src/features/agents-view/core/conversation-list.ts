import type { ConversationFacts } from './conversation-filters';
import type { AgentConversationEntity } from './recent-conversations';

export type ConversationSort = 'updated' | 'created';

/** The selected ordering key as epoch millis; invalid or missing dates sort last. */
export function sortConversationTimestamp(
  entity: Pick<AgentConversationEntity, 'updatedAt' | 'createdAt'>,
  sort: ConversationSort
): number {
  const value =
    sort === 'updated'
      ? (entity.updatedAt ?? entity.createdAt)
      : entity.createdAt;
  if (!value) return 0;
  const parsed = new Date(value).getTime();
  return Number.isNaN(parsed) ? 0 : parsed;
}

/** Return a new newest-first list without mutating the query's rows. */
export function sortConversations<
  Item extends Pick<AgentConversationEntity, 'updatedAt' | 'createdAt'>,
>(items: readonly Item[], sort: ConversationSort): Item[] {
  return items.toSorted(
    (left, right) =>
      sortConversationTimestamp(right, sort) -
      sortConversationTimestamp(left, sort)
  );
}

/** Favorites identify a conversation by entity type as well as id. */
export function favoriteConversationIdentity(item: {
  type: string;
  id: string;
}): string {
  return `${item.type}:${item.id}`;
}

/**
 * Pin Waiting on you, then Favorites, preserving the given order in each.
 * Waiting takes precedence: a waiting favorite stays under Waiting on you.
 */
export function partitionPinnedConversations<
  Item extends Pick<AgentConversationEntity, 'type' | 'id'>,
>(
  items: readonly Item[],
  factsOf: (item: Item) => ConversationFacts,
  favorites: ReadonlySet<string>
): { waiting: Item[]; favorites: Item[]; conversations: Item[] } {
  const waiting: Item[] = [];
  const pinned: Item[] = [];
  const conversations: Item[] = [];
  for (const item of items) {
    if (factsOf(item).state === 'waiting') waiting.push(item);
    else if (favorites.has(favoriteConversationIdentity(item)))
      pinned.push(item);
    else conversations.push(item);
  }
  return { waiting, favorites: pinned, conversations };
}
