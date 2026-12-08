/**
 * Bounded snapshot poll for a cloud session whose `external.url` is still
 * missing.
 *
 * Cursor mints that url inside the session's first prompt, and nothing
 * announces it on the wire, so a block opened from the magic chip mid-run
 * loads a snapshot without the "Open in Cursor" link. This query re-reads
 * the same GET the feed already used, on a short budget (~30s) that covers
 * a slow mint. A url-less row past the budget is a failed harness
 * follow-up, which no amount of polling can repair.
 */

import { thrownResultErrorHasCode, throwOnErr } from '@core/util/result';
import { agentHarnessServiceClient } from '@service-agent-harness/client';
import {
  type QueryClient,
  queryOptions,
  useQuery,
} from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { agentSessionKeys } from './keys';

/**
 * How often, and how many times, to re-read a Cursor session's snapshot
 * while its cursor.com url is still missing. Together they span ~30s, which
 * comfortably covers Cursor's agent creation inside the first prompt.
 */
export const EXTERNAL_URL_POLL_INTERVAL_MS = 2_000;
export const EXTERNAL_URL_POLL_ATTEMPTS = 15;

/**
 * Re-read an agent session snapshot while `sessionId` is set. Callers pass
 * `undefined` when the session is not a cloud harness, already has a url, or
 * has not loaded yet — the query disables rather than fetching.
 *
 * `gcTime: 0` drops the observer when the call site unmounts so reopening
 * the block gets a fresh budget. `retry: false` keeps one GET per attempt,
 * matching that budget. The default 5-minute `staleTime` would not stop
 * `refetchInterval`, but it would hide a remount fetch; zero keeps each
 * observer honest.
 */
export function useAgentSessionExternalUrlQuery(
  sessionId: Accessor<string | undefined>
) {
  return useQuery(() => agentSessionExternalUrlQueryOptions(sessionId()));
}

function agentSessionExternalUrlQueryOptions(id: string | undefined) {
  return queryOptions({
    queryKey: ['agentSession', 'externalUrl', id ?? ''] as const,
    queryFn: async () =>
      await throwOnErr(() => agentHarnessServiceClient.get(id!)),
    enabled: Boolean(id),
    // Stop once the url lands or the attempt budget is spent. Failed
    // fetches count too, so a streak of errors cannot poll forever.
    refetchInterval: (query) => {
      if (query.state.data?.external?.url) return false;
      const attempts =
        query.state.dataUpdateCount + query.state.errorUpdateCount;
      if (attempts >= EXTERNAL_URL_POLL_ATTEMPTS) return false;
      return EXTERNAL_URL_POLL_INTERVAL_MS;
    },
    retry: false,
    staleTime: 0,
    gcTime: 0,
  });
}

const STATUS_POLL_INTERVAL_MS = 5_000;
const MAX_STATUS_POLLS = 120;

/**
 * The harness refuses a session the viewer has no grant on, or too low a
 * grant, with a 401. Waiting does not change that: an approved access request
 * re-reads the query (`access-requests`), as do a remount and a gateway
 * reconnect, so a refused session is not polled. A 404 is a session whose
 * create has not landed yet, so it still is.
 */
function sessionRefused(error: unknown) {
  return (
    thrownResultErrorHasCode(error, 'UNAUTHORIZED') ||
    thrownResultErrorHasCode(error, 'FORBIDDEN')
  );
}

export function agentSessionQueryOptions(id: string) {
  return queryOptions({
    queryKey: agentSessionKeys.detail(id).queryKey,
    queryFn: () => throwOnErr(() => agentHarnessServiceClient.get(id)),
    staleTime: 0,
    retry: false,
    refetchInterval: (query) => {
      // Without this, a refusal leaves no data, which reads as "starting".
      if (sessionRefused(query.state.error)) return false;
      const attempts =
        query.state.dataUpdateCount + query.state.errorUpdateCount;
      if (attempts >= MAX_STATUS_POLLS) return false;
      const status = query.state.data?.status;
      const phase = status?.kind === 'event' ? status.event : status?.kind;
      if (!phase || phase === 'no_messages' || phase === 'booting')
        return STATUS_POLL_INTERVAL_MS;
      return false;
    },
  });
}

/**
 * Reads a session again after the viewer's access to it changed. With nothing
 * cached, a refetch joins a read still in flight, whose refusal predates the
 * change and would stop the poll again, so that read is cancelled first.
 */
export async function readAgentSessionAgain(client: QueryClient, id: string) {
  const filters = {
    queryKey: agentSessionKeys.detail(id).queryKey,
    exact: true,
  };
  await client.cancelQueries(filters);
  return client.invalidateQueries(filters);
}

/** Shared session metadata, polling only while the session is starting. */
export function useAgentSessionQuery(id: Accessor<string>) {
  return useQuery(() => agentSessionQueryOptions(id()));
}
