import type { ConversationFacts } from './conversation-filters';
import {
  partitionPinnedConversations,
  sortConversations,
} from './conversation-list';
import type { AgentConversationEntity } from './recent-conversations';
import type { RosterAgent } from './roster';

/** Only loaded rows participate; the identity includes the entity type. */
export function partitionPhoneConversations<
  Item extends AgentConversationEntity,
>(
  rows: readonly Item[],
  favorites: ReadonlySet<string>,
  factsOf: (row: Item) => ConversationFacts
) {
  return partitionPinnedConversations(
    sortConversations(rows, 'updated'),
    factsOf,
    favorites
  );
}

export function startableCustomAgents(roster: readonly RosterAgent[]) {
  return roster.filter(
    (agent) => agent.share !== 'system' && !agent.unavailableReason
  );
}
