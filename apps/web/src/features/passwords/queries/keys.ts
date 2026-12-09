import { createQueryKeys } from '@lukemorales/query-key-factory';

/** Keyed by the viewer's account, sign-in session and team (`PasswordScope.key`). */
export const passwordKeys = createQueryKeys('passwords', {
  agentRequests: (scope: string, itemId: string) => [
    scope,
    'agent-requests',
    itemId,
  ],
  agentAccess: (scope: string, agentAccountId: string) => [
    scope,
    'agent-access',
    agentAccountId,
  ],
});
