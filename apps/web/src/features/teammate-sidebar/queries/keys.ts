import { createQueryKeys } from '@lukemorales/query-key-factory';

/** Who an agent teammate knows, by the agent's user id. */
export const teammatePeopleKeys = createQueryKeys('teammate-people', {
  list: (agentId: string) => [agentId],
  card: (agentId: string, personId: string) => [agentId, personId],
});
