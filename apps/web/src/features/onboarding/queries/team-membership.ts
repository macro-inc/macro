import { userTeamsQueryOptions } from '@queries/team/teams';
import { useQuery } from '@tanstack/solid-query';
import { createMemo } from 'solid-js';
import type { Loadable, Team } from '../context/onboarding-context';
import { loadableQuery } from './loadable-query';

/**
 * The viewer's teams, confirmed with the server when this source mounts. The
 * shared cache can still hold a list read before an invite, invite link or
 * domain join, so a cached list is not trusted until a fetch made after mount
 * succeeds. Once confirmed, the list stays through a failed background refresh.
 */
export function useOnboardingTeams() {
  const query = useQuery(() => ({
    ...userTeamsQueryOptions(),
    refetchOnMount: 'always' as const,
  }));
  const confirmed = createMemo<boolean>(
    (previous) => previous || (query.isSuccess && query.isFetchedAfterMount),
    false
  );
  return {
    teams: (): Loadable<readonly Team[]> => {
      if (!confirmed()) return { t: query.isError ? 'error' : 'loading' };
      return loadableQuery(query, (data) =>
        data.map((team) => ({ name: team.name, ownerId: team.owner_id }))
      );
    },
    refetch: () => query.refetch(),
  };
}
