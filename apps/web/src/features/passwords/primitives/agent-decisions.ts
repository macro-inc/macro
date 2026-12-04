import { fireAndForget } from '@core/util/fireAndForget';
import type { PasswordAgentAccessRequestState } from '@service-storage/generated/schemas/passwordAgentAccessRequestState';
import type { PasswordAgentRevokeScope } from '@service-storage/generated/schemas/passwordAgentRevokeScope';
import { useQueryClient } from '@tanstack/solid-query';
import type { Result } from 'neverthrow';
import { createSignal } from 'solid-js';
import type { AgentRequestDecision } from '../core/types';
import type {
  AgentRequestFailure,
  AgentRequestSource,
} from '../queries/agent-requests';
import { passwordKeys } from '../queries/keys';

/**
 * Approve, deny and revoke agent access, one decision at a time. Each one,
 * applied or refused, rereads both lists of the same states in this scope:
 * an item's agents (Passwords) and an agent's items (its teammate sidebar),
 * so a request that changed meanwhile shows as changed, not as done.
 */
export function createAgentDecisions(options: {
  source: AgentRequestSource;
  scopeKey: () => string;
  /** The states the decisions are made from have read and aren't rereading. */
  settled: () => boolean;
  /** Names the decision's background work in telemetry. */
  name: string;
}) {
  const queryClient = useQueryClient();
  const [busy, setBusy] = createSignal(false);
  const [stale, setStale] = createSignal(false);
  const [failed, setFailed] = createSignal(false);

  async function decide(
    work: () => Promise<Result<unknown, AgentRequestFailure>>
  ) {
    if (busy() || !options.settled()) return;
    setBusy(true);
    setStale(false);
    setFailed(false);
    const result = await work();
    if (result.isErr()) {
      if (result.error === 'stale') setStale(true);
      else setFailed(true);
    }
    const scopeKey = options.scopeKey();
    await Promise.all([
      queryClient.invalidateQueries({
        queryKey: [...passwordKeys.agentRequests._def, scopeKey],
      }),
      queryClient.invalidateQueries({
        queryKey: [...passwordKeys.agentAccess._def, scopeKey],
      }),
    ]);
    setBusy(false);
  }

  const resolve = (
    state: PasswordAgentAccessRequestState,
    decision: AgentRequestDecision
  ) => {
    const requestId = state.requestId;
    if (!requestId) return;
    fireAndForget(
      decide(() =>
        options.source.resolve(
          state.itemId,
          requestId,
          decision === 'deny'
            ? { decision: 'deny', revision: state.revision }
            : {
                decision: 'approve',
                revision: state.revision,
                permission: decision,
              }
        )
      ),
      `${options.name}.resolve`
    );
  };

  const revoke = (
    state: PasswordAgentAccessRequestState,
    scope: PasswordAgentRevokeScope
  ) =>
    fireAndForget(
      decide(() =>
        options.source.revoke(state.itemId, state.agentAccountId, {
          expectedPermissionRevision: state.access.permissionRevision,
          scope,
        })
      ),
      `${options.name}.revoke`
    );

  return { busy, stale, failed, resolve, revoke };
}
