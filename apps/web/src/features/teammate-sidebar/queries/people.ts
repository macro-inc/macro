import { throwOnErr } from '@core/util/result';
import type { TraceContext } from '@macro-inc/observability';
import { queryOptions } from '@tanstack/solid-query';
import type { PeopleSource } from '../context/people-source';
import { teammatePeopleKeys } from './keys';

/**
 * A read under the pane's flow while it loads (`useFlowTrace`), so the
 * request joins the trace from the click; later refetches run in their own.
 */
function underTrace<T>(trace: TraceContext | undefined, read: () => T): T {
  return trace ? trace.run(read) : read();
}

// Cached callbacks outlive the hooks; keep hook scope out of these closures.
export function peopleListQueryOptions(
  source: PeopleSource,
  agentId: string,
  trace?: TraceContext
) {
  return queryOptions({
    queryKey: teammatePeopleKeys.list(agentId).queryKey,
    queryFn: () => throwOnErr(() => underTrace(trace, () => source.list())),
  });
}

export function personCardQueryOptions(
  source: PeopleSource,
  agentId: string,
  personId: string,
  trace?: TraceContext
) {
  return queryOptions({
    queryKey: teammatePeopleKeys.card(agentId, personId).queryKey,
    queryFn: () =>
      throwOnErr(() => underTrace(trace, () => source.card(personId))),
  });
}
