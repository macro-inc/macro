import type { AgentRequestDecision } from '@app/features/passwords/core/types';
import {
  type AgentRequestFailure,
  type AgentRequestSource,
  agentAccessQueryOptions,
} from '@app/features/passwords/queries/agent-requests';
import { passwordKeys } from '@app/features/passwords/queries/keys';
import { fireAndForget } from '@core/util/fireAndForget';
import type { PasswordAgentAccessRequestState } from '@service-storage/generated/schemas/passwordAgentAccessRequestState';
import type { PasswordAgentRevokeScope } from '@service-storage/generated/schemas/passwordAgentRevokeScope';
import { useQuery, useQueryClient } from '@tanstack/solid-query';
import type { Result } from 'neverthrow';
import { createSignal } from 'solid-js';

/** A state the teammate holds or waits for; the rest list nothing to act on. */
function matters(state: PasswordAgentAccessRequestState): boolean {
  return (
    state.status === 'pending' ||
    state.access.useBasis != null ||
    state.access.grantPermission != null
  );
}

/**
 * One agent's access across the team's items: what it waits for, first, and
 * what it holds, with approve, deny and revoke. Each decision rereads the
 * list, so a request that changed meanwhile shows as changed, not as done.
 */
export function createAgentAccess(options: {
  source: AgentRequestSource;
  scopeKey: string;
  agentAccountId: () => string;
}) {
  const queryClient = useQueryClient();
  const key = () =>
    passwordKeys.agentAccess(options.scopeKey, options.agentAccountId())
      .queryKey;
  const states = useQuery(() =>
    agentAccessQueryOptions(
      options.scopeKey,
      options.source,
      options.agentAccountId()
    )
  );
  const [busy, setBusy] = createSignal(false);
  const [stale, setStale] = createSignal(false);
  const [failed, setFailed] = createSignal(false);

  const loaded = () => (states.isPending ? [] : (states.data ?? []));
  const pending = () =>
    loaded().filter((state) => state.status === 'pending' && matters(state));
  const held = () =>
    loaded().filter((state) => state.status !== 'pending' && matters(state));

  async function settle(
    work: () => Promise<Result<unknown, AgentRequestFailure>>
  ) {
    if (busy() || states.isFetching || !states.isSuccess) return;
    setBusy(true);
    setStale(false);
    setFailed(false);
    const result = await work();
    if (result.isErr()) {
      if (result.error === 'stale') setStale(true);
      else setFailed(true);
    }
    await queryClient.invalidateQueries({ queryKey: key() });
    // The item's own review in Passwords reads the same states.
    await queryClient.invalidateQueries({
      queryKey: passwordKeys.agentRequests._def,
    });
    setBusy(false);
  }

  const resolve = (
    state: PasswordAgentAccessRequestState,
    decision: AgentRequestDecision
  ) => {
    const requestId = state.requestId;
    if (!requestId) return;
    fireAndForget(
      settle(() =>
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
      'teammate-sidebar.access.resolve'
    );
  };

  const revoke = (
    state: PasswordAgentAccessRequestState,
    scope: PasswordAgentRevokeScope
  ) =>
    fireAndForget(
      settle(() =>
        options.source.revoke(state.itemId, state.agentAccountId, {
          expectedPermissionRevision: state.access.permissionRevision,
          scope,
        })
      ),
      'teammate-sidebar.access.revoke'
    );

  return {
    pending,
    held,
    isPending: () => states.isPending,
    error: () => states.isError,
    retry: () =>
      fireAndForget(states.refetch(), 'teammate-sidebar.access.retry'),
    busy: () => busy() || states.isFetching,
    stale: () => stale() && states.isSuccess && !busy() && !states.isFetching,
    failed,
    resolve,
    revoke,
  };
}
