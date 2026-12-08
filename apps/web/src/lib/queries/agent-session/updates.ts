import { throwOnErr } from '@core/util/result';
import { agentHarnessServiceClient } from '@service-agent-harness/client';
import { queryOptions, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { agentSessionUpdatesKeys } from './keys';

/** A stall is 20 minutes long, so a couple of minutes late is still timely. */
const UPDATES_REFRESH_MS = 2 * 60_000;

function stalledAgentSessionsQueryOptions(
  userId: string | undefined,
  enabled: boolean
) {
  return queryOptions({
    queryKey: agentSessionUpdatesKeys.owner(userId).queryKey,
    queryFn: () =>
      throwOnErr(() => agentHarnessServiceClient.listStalledUpdates()),
    enabled: Boolean(userId) && enabled,
    staleTime: UPDATES_REFRESH_MS / 2,
    refetchInterval: UPDATES_REFRESH_MS,
  });
}

/**
 * The owner's coding sessions the server reports as stalled. The server
 * judges a stall by the newest log entry; the session row's own timestamp is
 * not bumped while an agent streams.
 */
export function useStalledAgentSessionsQuery(
  userId: Accessor<string | undefined>,
  enabled: Accessor<boolean>
) {
  return useQuery(() => stalledAgentSessionsQueryOptions(userId(), enabled()));
}
