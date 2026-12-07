import { createAgentDecisions } from '@app/features/passwords/primitives/agent-decisions';
import {
  type AgentRequestSource,
  agentAccessQueryOptions,
} from '@app/features/passwords/queries/agent-requests';
import { fireAndForget } from '@core/util/fireAndForget';
import type { PasswordAgentAccessRequestState } from '@service-storage/generated/schemas/passwordAgentAccessRequestState';
import { useQuery } from '@tanstack/solid-query';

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
 * what it holds, with approve, deny and revoke (`createAgentDecisions`).
 */
export function createAgentAccess(options: {
  source: AgentRequestSource;
  scopeKey: string;
  agentAccountId: () => string;
}) {
  const states = useQuery(() =>
    agentAccessQueryOptions(
      options.scopeKey,
      options.source,
      options.agentAccountId()
    )
  );
  const decisions = createAgentDecisions({
    source: options.source,
    scopeKey: () => options.scopeKey,
    settled: () => !states.isFetching && states.isSuccess,
    name: 'teammate-sidebar.access',
  });

  const loaded = () => (states.isPending ? [] : (states.data ?? []));
  const pending = () =>
    loaded().filter((state) => state.status === 'pending' && matters(state));
  const held = () =>
    loaded().filter((state) => state.status !== 'pending' && matters(state));

  return {
    pending,
    held,
    isPending: () => states.isPending,
    error: () => states.isError,
    retry: () =>
      fireAndForget(states.refetch(), 'teammate-sidebar.access.retry'),
    busy: () => decisions.busy() || states.isFetching,
    stale: () =>
      decisions.stale() &&
      states.isSuccess &&
      !decisions.busy() &&
      !states.isFetching,
    failed: decisions.failed,
    resolve: decisions.resolve,
    revoke: decisions.revoke,
  };
}
