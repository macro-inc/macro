import { throwOnErr } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import { agentHarnessServiceClient } from '@service-agent-harness/client';
import type { StdioServer } from '@service-agent-harness/generated/schemas';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { queryClient } from '../client';
import { teamAgentKeys } from './keys';

export type { StdioServer } from '@service-agent-harness/generated/schemas';

type SetStdioServerArgs = { userId: string; name: string; enabled: boolean };
type Snapshot = { previous: StdioServer[] | undefined };

// Cached callbacks outlive the hooks; keep hook scope out of these closures.
function stdioServersOptions(userId: string) {
  return queryOptions({
    queryKey: teamAgentKeys.stdioServers(userId).queryKey,
    enabled: !!userId,
    queryFn: () =>
      Telemetry.span('team-agent.stdio-servers.load', async (span) => {
        span.setAttr('agent.user_id', userId);
        const servers = await throwOnErr(() =>
          agentHarnessServiceClient.teammateStdioServers(userId)
        );
        span.setAttr('stdio_server.count', servers.length);
        return servers;
      }),
  });
}

/**
 * The local stdio servers an agent teammate's image can run, each on or off.
 * Only its owner (the person who invited it) can read them.
 */
export function useTeammateStdioServersQuery(userId: Accessor<string>) {
  return useQuery(() => ({
    ...stdioServersOptions(userId()),
    reconcile: 'name',
  }));
}

async function setStdioServer(vars: SetStdioServerArgs) {
  await Telemetry.span('team-agent.stdio-server.set', async (span) => {
    span.setAttr('agent.user_id', vars.userId);
    // Names come from the image's own catalog, not from people.
    span.setAttr('stdio_server.name', vars.name);
    span.setAttr('stdio_server.enabled', vars.enabled);
    try {
      await throwOnErr(() =>
        agentHarnessServiceClient.setTeammateStdioServer(
          vars.userId,
          vars.name,
          vars.enabled
        )
      );
    } catch (error) {
      span.error('Turning a teammate stdio server on or off failed');
      throw error;
    }
  });
}

/** Show the switch where it was moved at once; put it back if the save fails. */
async function applySet(vars: SetStdioServerArgs): Promise<Snapshot> {
  const key = teamAgentKeys.stdioServers(vars.userId).queryKey;
  // A read already on its way would put the old switch back.
  await queryClient.cancelQueries({ queryKey: key });
  const current = queryClient.getQueryData<StdioServer[]>(key);
  // Readers reconcile by name, which writes into the cached rows.
  const previous = current?.map((server) => ({ ...server }));
  queryClient.setQueryData(key, (servers: StdioServer[] | undefined) =>
    servers?.map((server) =>
      server.name === vars.name ? { ...server, enabled: vars.enabled } : server
    )
  );
  return { previous };
}

function rollbackSet(
  _error: unknown,
  vars: SetStdioServerArgs,
  context: Snapshot | undefined
) {
  if (!context) return;
  queryClient.setQueryData(
    teamAgentKeys.stdioServers(vars.userId).queryKey,
    context.previous
  );
}

async function settleSet(
  _result: unknown,
  _error: unknown,
  vars: SetStdioServerArgs
) {
  await queryClient.invalidateQueries({
    queryKey: teamAgentKeys.stdioServers(vars.userId).queryKey,
  });
}

/** Turn one of an owned teammate's local stdio servers on or off. */
export function useSetTeammateStdioServerMutation() {
  return useMutation(() => ({
    retry: false,
    mutationFn: setStdioServer,
    onMutate: applySet,
    onError: rollbackSet,
    onSettled: settleSet,
  }));
}
