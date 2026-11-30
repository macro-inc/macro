import { fireAndForget } from '@core/util/fireAndForget';
import { userTeamsQueryOptions } from '@queries/team/teams';
import { useQuery } from '@tanstack/solid-query';
import { createSignal, onMount } from 'solid-js';
import type { Loadable, Team } from '../context/onboarding-context';
import { loadableQuery } from './loadable-query';

/**
 * The viewer's teams, read again from the server when onboarding opens. The
 * shared cache can still hold a list read before an invite, invite link or
 * domain join, so the list stays loading until a request started on entry
 * settles; that request replaces one already in flight rather than joining
 * it. If it fails, the cached list (if any) stands in for it.
 */
export function useOnboardingTeams() {
  const query = useQuery(() => ({
    ...userTeamsQueryOptions(),
    refetchOnMount: false,
  }));
  const [entryReadSettled, setEntryReadSettled] = createSignal(false);
  const readOnEntry = async () => {
    await query.refetch({ cancelRefetch: true });
    setEntryReadSettled(true);
  };
  onMount(() => fireAndForget(readOnEntry(), 'onboarding'));
  return {
    teams: (): Loadable<readonly Team[]> => {
      if (!entryReadSettled()) return { t: 'loading' };
      return loadableQuery(query, (data) =>
        data.map((team) => ({ name: team.name, ownerId: team.owner_id }))
      );
    },
    refetch: () => query.refetch(),
  };
}
