import { throwOnErr } from '@core/util/result';
import { agentHarnessServiceClient } from '@service-agent-harness/client';
import { teamAgentsClient } from '@service-auth/team-agents';
import { queryOptions, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { queryClient } from '../client';
import { teamAgentKeys } from './keys';
import { warmTeamAgentMailbox } from './mail';

/** The day's costs and the browser network are read again this often while shown. */
const OVERSIGHT_POLL_MS = 60_000;

function costsQueryOptions(agentUserId: string, month: string) {
  return queryOptions({
    queryKey: teamAgentKeys.costs(agentUserId, month).queryKey,
    queryFn: () => throwOnErr(() => teamAgentsClient.costs(agentUserId, month)),
    refetchInterval: OVERSIGHT_POLL_MS,
  });
}

/**
 * Enough of a teammate's browser network changes to say how it browses now
 * and in which country (`browserNetworkState`).
 */
const BROWSER_NETWORK_EVENTS = 20;

function browserNetworkQueryOptions(agentUserId: string) {
  return queryOptions({
    queryKey: teamAgentKeys.browserNetwork(agentUserId).queryKey,
    queryFn: () =>
      throwOnErr(() =>
        agentHarnessServiceClient.browserNetworkEvents(
          agentUserId,
          BROWSER_NETWORK_EVENTS
        )
      ),
    refetchInterval: OVERSIGHT_POLL_MS,
  });
}

/**
 * An agent teammate's latest browser network changes, newest first; its
 * team's owner and admins only.
 */
export function useTeamAgentBrowserNetworkQuery(
  agentUserId: Accessor<string>,
  enabled: Accessor<boolean>
) {
  return useQuery(() => ({
    ...browserNetworkQueryOptions(agentUserId()),
    enabled: enabled(),
  }));
}

/** What an agent teammate cost in a month (`YYYY-MM`, UTC), by day. */
export function useTeamAgentCostsQuery(
  agentUserId: Accessor<string>,
  month: Accessor<string>
) {
  return useQuery(() => costsQueryOptions(agentUserId(), month()));
}

/**
 * Starts the owner-only reads of a teammate's sidebar (its mailbox with the
 * first page of mail, this month's costs) as its DM opens, so each pane
 * opens on data.
 */
export function prefetchTeammateOversight(agentUserId: string, month: string) {
  warmTeamAgentMailbox(agentUserId);
  queryClient.prefetchQuery(costsQueryOptions(agentUserId, month));
}
