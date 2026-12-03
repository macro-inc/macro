import { throwOnErr } from '@core/util/result';
import { agentHarnessServiceClient } from '@service-agent-harness/client';
import { teamAgentsClient } from '@service-auth/team-agents';
import {
  infiniteQueryOptions,
  queryOptions,
  useInfiniteQuery,
  useQuery,
} from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { queryClient } from '../client';
import { teamAgentKeys } from './keys';

/** New mail and the day's costs are read again this often while shown. */
const OVERSIGHT_POLL_MS = 60_000;
/** A mailbox being set up (at Add) is read again this often until it has an address. */
const MAILBOX_SETUP_POLL_MS = 5_000;
/** A setup that failed is retried by the server on its own schedule; read it less often. */
const MAILBOX_FAILED_POLL_MS = 30_000;

// Cached callbacks outlive the hooks; keep hook scope out of these closures.
function mailboxQueryOptions(agentUserId: string) {
  return queryOptions({
    queryKey: teamAgentKeys.mailbox(agentUserId).queryKey,
    queryFn: () => throwOnErr(() => teamAgentsClient.mailbox(agentUserId)),
    refetchInterval: (query) => {
      const mailbox = query.state.data;
      if (!mailbox || mailbox.address) return false;
      return mailbox.setup.state === 'failed'
        ? MAILBOX_FAILED_POLL_MS
        : MAILBOX_SETUP_POLL_MS;
    },
  });
}

function mailQueryOptions(agentUserId: string) {
  return infiniteQueryOptions({
    queryKey: teamAgentKeys.mail(agentUserId).queryKey,
    queryFn: ({ pageParam }) =>
      throwOnErr(() => teamAgentsClient.mail(agentUserId, pageParam)),
    initialPageParam: undefined as string | undefined,
    getNextPageParam: (page) => page.nextCursor ?? undefined,
    refetchInterval: OVERSIGHT_POLL_MS,
  });
}

function mailMessageQueryOptions(agentUserId: string, messageId: string) {
  return queryOptions({
    queryKey: teamAgentKeys.mailMessage(agentUserId, messageId).queryKey,
    queryFn: () =>
      throwOnErr(() => teamAgentsClient.mailMessage(agentUserId, messageId)),
    enabled: !!messageId,
  });
}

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

/** An agent teammate's mailbox address; its team's owner and admins only. */
export function useTeamAgentMailboxQuery(agentUserId: Accessor<string>) {
  return useQuery(() => mailboxQueryOptions(agentUserId()));
}

/** An agent teammate's mail, newest first, a page at a time. */
export function useTeamAgentMailQuery(agentUserId: Accessor<string>) {
  return useInfiniteQuery(() => mailQueryOptions(agentUserId()));
}

/** One message of an agent teammate's mail, with its body. */
export function useTeamAgentMailMessageQuery(
  agentUserId: Accessor<string>,
  messageId: Accessor<string>
) {
  return useQuery(() => mailMessageQueryOptions(agentUserId(), messageId()));
}

/** What an agent teammate cost in a month (`YYYY-MM`, UTC), by day. */
export function useTeamAgentCostsQuery(
  agentUserId: Accessor<string>,
  month: Accessor<string>
) {
  return useQuery(() => costsQueryOptions(agentUserId(), month()));
}

/**
 * Starts the owner-only reads of a teammate's sidebar (mailbox, first page
 * of mail, this month's costs) as its DM opens, so each pane opens on data.
 */
export function prefetchTeammateOversight(agentUserId: string, month: string) {
  queryClient.prefetchQuery(mailboxQueryOptions(agentUserId));
  queryClient.prefetchInfiniteQuery(mailQueryOptions(agentUserId));
  queryClient.prefetchQuery(costsQueryOptions(agentUserId, month));
}
