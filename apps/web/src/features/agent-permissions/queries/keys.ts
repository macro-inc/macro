import { createQueryKeys } from '@lukemorales/query-key-factory';

export const agentPermissionsKeys = createQueryKeys('agentPermissions', {
  agentPolicy: (agentId: string) => [agentId],
  catalog: null,
});
