import { queryOptions } from '@tanstack/solid-query';
import type { PeopleSource } from '../context/people-source';
import { teammatePeopleKeys } from './keys';

export function peopleListQueryOptions(source: PeopleSource, agentId: string) {
  return queryOptions({
    queryKey: teammatePeopleKeys.list(agentId).queryKey,
    queryFn: () => source.list(),
  });
}

export function personCardQueryOptions(
  source: PeopleSource,
  agentId: string,
  personId: string
) {
  return queryOptions({
    queryKey: teammatePeopleKeys.card(agentId, personId).queryKey,
    // A query never resolves to undefined: no record reads as null.
    queryFn: async () => (await source.card(personId)) ?? null,
  });
}
