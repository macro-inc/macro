import { throwOnErr } from '@core/util/result';
import {
  assertQueryAccount,
  type QueryAccount,
} from '@queries/auth/account-scope';
import { useQueryAccount } from '@queries/auth/use-query-account';
import { authServiceClient } from '@service-auth/client';
import { queryOptions, useQuery, useQueryClient } from '@tanstack/solid-query';
import { createUniqueId, untrack } from 'solid-js';
import type { Loadable, Team } from '../context/onboarding-context';
import { onboardingTeamKeys } from './keys';
import { loadableQuery } from './loadable-query';

/** The teams one account belonged to when this onboarding entry read them. */
type TeamList = { account: QueryAccount; teams: readonly Team[] };

const sameAccount = (a: QueryAccount, b: QueryAccount) =>
  a.userId === b.userId && a.session === b.session;

async function readTeamList(
  account: QueryAccount | undefined
): Promise<TeamList> {
  assertQueryAccount(account);
  const teams = await throwOnErr(() => authServiceClient.getUserTeams());
  // A sign-in in place while the request was out: the list is someone else's.
  assertQueryAccount(account);
  return {
    account,
    teams: teams.map((team) => ({ name: team.name, ownerId: team.owner_id })),
  };
}

function teamListOptions(owner: string, account: QueryAccount | undefined) {
  return queryOptions({
    queryKey: onboardingTeamKeys.list(owner, account).queryKey,
    queryFn: () => readTeamList(account),
    enabled: !!account,
    gcTime: 0,
    staleTime: Infinity,
    refetchOnWindowFocus: false,
  });
}

/**
 * The viewer's teams, read from the server when onboarding opens. The shared
 * team cache can hold a list read before an invite, invite link or domain
 * join, so this list has a query of its own, keyed by this entry, the account
 * and the sign-in: nothing read before entry or for another sign-in can stand
 * in for it, and no other reader can cancel or join its request. A failed
 * refresh keeps the list already read. While offline with nothing read, the
 * list reports an error instead of loading, and reads once back online.
 */
export function useOnboardingTeams() {
  const client = useQueryClient();
  const account = useQueryAccount();
  const owner = createUniqueId();
  const query = useQuery(() => teamListOptions(owner, account()));

  return {
    teams: (): Loadable<readonly Team[]> => {
      const current = account();
      if (!current) return { t: 'loading' };
      if (query.isPending && query.fetchStatus === 'paused')
        return { t: 'error' };
      const list = loadableQuery(query, (read) => read);
      if (list.t !== 'ready') return list;
      return sameAccount(list.value.account, current)
        ? { t: 'ready', value: list.value.teams }
        : { t: 'loading' };
    },
    /** Reads the list again; a failure keeps the list already read. */
    refetch: async () => {
      if (untrack(account)) await query.refetch();
    },
    /** Drops the list read so far, which a join just made stale, and reads
     * it again: until that read lands the list is loading, and if it fails
     * the list reports an error rather than the stale one. */
    replace: async () => {
      const current = untrack(account);
      if (!current) return;
      await client.resetQueries({
        queryKey: onboardingTeamKeys.list(owner, current).queryKey,
        exact: true,
      });
    },
    /**
     * Binds a team about to be created to the account creating it. The
     * returned function adds that team to the account's list without reading
     * it again, and does nothing if another account signed in meanwhile: that
     * account's list is its own read's.
     */
    adopter: () => {
      const creator = untrack(account);
      return async (team: Team) => {
        const current = untrack(account);
        if (!creator || !current || !sameAccount(creator, current)) return;
        const queryKey = onboardingTeamKeys.list(owner, current).queryKey;
        // A read already out may predate the team; it must not replace it.
        await client.cancelQueries({ queryKey, exact: true });
        client.setQueryData<TeamList>(queryKey, (list) => ({
          account: current,
          teams: [...(list?.teams ?? []), team],
        }));
      };
    },
  };
}
