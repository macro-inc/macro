import { throwOnErr } from '@core/util/result';
import { agentHarnessServiceClient } from '@service-agent-harness/client';
import { queryOptions, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { usePanePoll } from '../pane-poll';
import { agentCodeExecutionKeys } from './keys';

/** Poll while execution is running, including the brief create-to-persist race. */
export function useAgentCodeExecutionQuery(
  sessionId: Accessor<string>,
  executionId: Accessor<string | undefined>
) {
  // Polls only while the view's pane is on screen (not a background tab).
  const live = usePanePoll(
    () =>
      agentCodeExecutionKeys.detail(sessionId(), executionId() ?? '').queryKey
  );
  return useQuery(() =>
    agentCodeExecutionQueryOptions(sessionId(), executionId(), live())
  );
}

export function agentCodeExecutionQueryOptions(
  session: string,
  execution: string | undefined,
  live = true
) {
  return queryOptions({
    queryKey: agentCodeExecutionKeys.detail(session, execution ?? '').queryKey,
    queryFn: () =>
      throwOnErr(() =>
        agentHarnessServiceClient.getCodeExecution(session, execution!)
      ),
    enabled: Boolean(session && execution),
    retry: 1,
    staleTime: Number.POSITIVE_INFINITY,
    refetchInterval: (query) =>
      live &&
      (!query.state.data || query.state.data.status === 'running') &&
      query.state.dataUpdateCount + query.state.errorUpdateCount < 40
        ? 1000
        : false,
  });
}
