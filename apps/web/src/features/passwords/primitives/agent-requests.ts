import { fireAndForget } from '@core/util/fireAndForget';
import type { PasswordAgentAccessRequestState } from '@service-storage/generated/schemas/passwordAgentAccessRequestState';
import { useQuery } from '@tanstack/solid-query';
import { usePasswords } from '../context/passwords-context';
import {
  type AgentRequestSource,
  agentRequestsQueryOptions,
} from '../queries/agent-requests';
import { createAgentDecisions } from './agent-decisions';

/**
 * Review state for one item's agents. Until the list loads there are no rows,
 * so a reviewer's item never waits on, or suspends for, its agent list.
 */
export function createAgentRequests(
  source: AgentRequestSource,
  itemId: () => string
) {
  const { scope, displayName } = usePasswords();
  const states = useQuery(() =>
    agentRequestsQueryOptions(scope.key, source, itemId())
  );
  const decisions = createAgentDecisions({
    source,
    scopeKey: () => scope.key,
    settled: () => !states.isFetching && states.isSuccess,
    name: 'passwords-agent-requests',
  });
  const pending = () =>
    states.isPending ||
    (decisions.stale() && (decisions.busy() || states.isFetching));
  /** Agents waiting for, or holding, access, only after a successful current read. */
  const shown = (): PasswordAgentAccessRequestState[] =>
    states.isSuccess && !pending()
      ? states.data.filter(
          (state) =>
            state.status === 'pending' ||
            state.access.useBasis != null ||
            state.access.grantPermission != null
        )
      : [];

  return {
    shown,
    nameOf: displayName,
    busy: () => decisions.busy() || states.isFetching,
    pending,
    error: () => states.isError,
    retry: () =>
      fireAndForget(states.refetch(), 'passwords-agent-requests-retry'),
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
