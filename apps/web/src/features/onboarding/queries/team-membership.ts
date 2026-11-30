import { userTeamsQueryOptions } from '@queries/team/teams';
import { useQuery } from '@tanstack/solid-query';
import { type Accessor, createMemo, on } from 'solid-js';
import type { Loadable, Team } from '../context/onboarding-context';
import { loadableQuery } from './loadable-query';

/** A domain join can happen outside this tab. Confirm the team list on
 * entry, then keep the verified result across background refresh failures. */
export function useOnboardingTeams(userId: Accessor<string | undefined>) {
  const membership = createMemo(
    on(userId, (id) => {
      if (!id) return;
      const query = useQuery(() => ({
        ...userTeamsQueryOptions(id),
        refetchOnMount: 'always' as const,
      }));
      const verified = createMemo<boolean>(
        (previous) =>
          previous || (query.isSuccess && query.isFetchedAfterMount),
        false
      );
      return { query, verified };
    })
  );
  return {
    teams: (): Loadable<readonly Team[]> => {
      const current = membership();
      if (!current?.verified())
        return { t: current?.query.isError ? 'error' : 'loading' };
      return loadableQuery(current.query, (data) =>
        data.map((team) => ({ name: team.name, ownerId: team.owner_id }))
      );
    },
    refetch: async () => {
      await membership()?.query.refetch();
    },
  };
}
