import { createQueryKeys } from '@lukemorales/query-key-factory';

export const accountManagerKeys = createQueryKeys('accountManagers', {
  list: null,
  history: null,
  activity: (id: string) => [id],
  team: null,
  grant: (id: string) => [id],
  pair: (counterpartyId: string) => [counterpartyId],
});
