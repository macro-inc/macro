import { createQueryKeys } from '@lukemorales/query-key-factory';

export const connectorKeys = createQueryKeys('connectors', {
  list: null,
  importEligibility: (offered: readonly string[]) => [offered],
  catalog: (search: string) => [search],
  catalogIcons: null,
});
