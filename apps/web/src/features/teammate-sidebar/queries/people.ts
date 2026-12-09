import { throwOnErr } from '@core/util/result';
import { queryOptions } from '@tanstack/solid-query';
import type { PeopleRead, PeopleSource } from '../context/people-source';
import { teammatePeopleKeys } from './keys';

/** A sleeping computer is asked again this often while the pane shows it. */
const ASLEEP_POLL_MS = 60_000;
/** Records read from the computer count as fresh this long. */
const READY_STALE_MS = 60_000;

/** The part of a cached people query its policies read. */
type PeopleQuery = { readonly state: { readonly data?: PeopleRead<unknown> } };

/**
 * Only records stay fresh: an asleep, outdated or unreachable answer is read
 * again the next time the pane opens, so a computer woken meanwhile shows.
 */
function peopleStaleTime(query: PeopleQuery): number {
  return query.state.data?.state === 'ready' ? READY_STALE_MS : 0;
}

function peopleRefetchInterval(query: PeopleQuery): number | false {
  return query.state.data?.state === 'asleep' ? ASLEEP_POLL_MS : false;
}

// Cached callbacks outlive the hooks; keep hook scope out of these closures.
// The query client runs each read in the flow that created it
// (`traceQueriesToFlows`), so the request joins the pane's trace.
export function peopleListQueryOptions(source: PeopleSource, agentId: string) {
  return queryOptions({
    queryKey: teammatePeopleKeys.list(agentId).queryKey,
    queryFn: () => throwOnErr(() => source.list()),
    staleTime: peopleStaleTime,
    refetchInterval: peopleRefetchInterval,
  });
}

export function personCardQueryOptions(
  source: PeopleSource,
  agentId: string,
  personId: string
) {
  return queryOptions({
    queryKey: teammatePeopleKeys.card(agentId, personId).queryKey,
    queryFn: () => throwOnErr(() => source.card(personId)),
    staleTime: peopleStaleTime,
    refetchInterval: peopleRefetchInterval,
  });
}
