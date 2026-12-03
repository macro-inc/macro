// Atlas's password access from memory: one request waiting, one item it uses.
import type { PasswordAgentAccessRequestState } from '@service-storage/generated/schemas/passwordAgentAccessRequestState';
import { ok } from 'neverthrow';
import type { AgentRequestSource } from '../../../passwords/queries/agent-requests';
import { AGENT, EMPTY } from './data';

export * from '../../../passwords/queries/agent-requests';

const pending: PasswordAgentAccessRequestState = {
  requestId: 'request-1',
  itemId: 'item-aws',
  agentAccountId: AGENT,
  permission: 'view',
  status: 'pending',
  revision: 1,
  updatedAt: '2026-12-01T15:00:00Z',
  access: {
    status: 'pending',
    useBasis: null,
    grantPermission: null,
    canUpdate: false,
    canSetTotp: false,
    permissionRevision: 1,
    pendingRequestId: 'request-1',
  },
};

const held: PasswordAgentAccessRequestState = {
  requestId: null,
  itemId: 'item-github',
  agentAccountId: AGENT,
  status: 'approved',
  revision: 2,
  updatedAt: '2026-11-28T10:00:00Z',
  access: {
    status: 'usable',
    useBasis: 'approved_grant',
    grantPermission: 'edit',
    canUpdate: true,
    canSetTotp: false,
    permissionRevision: 2,
    pendingRequestId: null,
  },
};

let states = EMPTY ? [] : [pending, held];

export function createAgentRequestSource(): AgentRequestSource {
  return {
    forItem: async (itemId) =>
      ok(states.filter((state) => state.itemId === itemId)),
    forAgent: async () => ok(states),
    resolve: async (_itemId, requestId, decision) => {
      const approved: PasswordAgentAccessRequestState = {
        ...pending,
        requestId,
        status: decision.decision === 'deny' ? 'denied' : 'approved',
        revision: pending.revision + 1,
        access: {
          ...pending.access,
          status: decision.decision === 'deny' ? 'request_access' : 'usable',
          useBasis: decision.decision === 'deny' ? null : 'approved_grant',
          grantPermission:
            decision.decision === 'deny' ? null : decision.permission,
          pendingRequestId: null,
        },
      };
      states = states.map((state) =>
        state.requestId === requestId ? approved : state
      );
      return ok(approved);
    },
    revoke: async (itemId) => {
      const revoked = states.find((state) => state.itemId === itemId) ?? held;
      states = states.filter((state) => state.itemId !== itemId);
      return ok({ ...revoked.access, useBasis: null, grantPermission: null });
    },
  };
}
