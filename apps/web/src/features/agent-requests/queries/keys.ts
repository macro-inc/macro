import { createQueryKeys } from '@lukemorales/query-key-factory';

/** Keyed by the viewer's account, sign-in session and team, as the vault is. */
export const agentRequestKeys = createQueryKeys('agentRequests', {
  state: (scope: string, requestId: string) => [scope, requestId],
  approval: (scope: string, requestId: string) => [scope, requestId],
});
