import { fireAndForget } from '@core/util/fireAndForget';
import type { QueryAccount } from '@queries/auth/account-scope';
import { useQueryAccount } from '@queries/auth/use-query-account';
import { userTeamsQueryOptions } from '@queries/team/teams';
import {
  isCancelledError,
  useQuery,
  useQueryClient,
} from '@tanstack/solid-query';
import { ResultAsync } from 'neverthrow';
import { createEffect, createSignal, on, untrack } from 'solid-js';
import type { Loadable, Team } from '../context/onboarding-context';
import { loadableQuery } from './loadable-query';

/** The account a read on entry confirmed the list for, and whether it did. */
type EntryRead = { account: QueryAccount; confirmed: boolean };

/** Reads another reader may cancel before one lands; then the read fails. */
const ENTRY_READ_ATTEMPTS = 3;

const sameAccount = (a: QueryAccount, b: QueryAccount) =>
  a.userId === b.userId && a.session === b.session;

/**
 * Reads the list until a read of its own lands. Another reader can cancel it
 * first: TanStack then puts back the list it held before (which may predate a
 * join) and answers with that, so only a new data update counts.
 */
async function readToTheEnd(
  read: () => Promise<unknown>,
  dataUpdates: () => number
): Promise<boolean> {
  for (let attempt = 0; attempt < ENTRY_READ_ATTEMPTS; attempt += 1) {
    const before = dataUpdates();
    const result = await ResultAsync.fromPromise(read(), (error) => error);
    if (result.isErr() && !isCancelledError(result.error)) return false;
    if (dataUpdates() > before) return true;
  }
  return false;
}

/**
 * The viewer's teams, read again from the server when onboarding opens. The
 * shared cache can still hold a list read before an invite, invite link or
 * domain join, or another account's list after a sign-in in place, so the
 * list stays loading until a request started on entry, for this account and
 * sign-in, settles. If it fails, the list reports an error: nothing cached
 * before it stands in. While offline the read waits for a connection, and the
 * list reports an error meanwhile instead of loading.
 */
export function useOnboardingTeams() {
  const client = useQueryClient();
  const account = useQueryAccount();
  // With nothing cached, TanStack joins a read already in flight instead of
  // replacing it, and that read may have started before the join. Captured
  // before this observer can start a read of its own.
  const key = userTeamsQueryOptions().queryKey;
  const earlier = client.getQueryState(key);
  let earlierRead =
    earlier !== undefined &&
    earlier.fetchStatus !== 'idle' &&
    earlier.data === undefined;
  const query = useQuery(() => ({
    ...userTeamsQueryOptions(),
    refetchOnMount: false,
  }));
  const [entryRead, setEntryRead] = createSignal<EntryRead>();

  const readFor = async (reader: QueryAccount) => {
    if (earlierRead) {
      earlierRead = false;
      await query.refetch({ cancelRefetch: false });
    }
    const confirmed = await readToTheEnd(
      () => query.refetch({ throwOnError: true }),
      () => client.getQueryState(key)?.dataUpdateCount ?? 0
    );
    const current = untrack(account);
    if (current && sameAccount(current, reader))
      setEntryRead({ account: reader, confirmed });
  };
  const readAgain = async () => {
    const current = untrack(account);
    if (current) await readFor(current);
  };

  // On entry, and again after a sign-in replaces the session.
  createEffect(
    on(
      () => {
        const current = account();
        return current && `${current.session}:${current.userId}`;
      },
      (scope) => {
        if (scope) fireAndForget(readAgain(), 'onboarding');
      }
    )
  );

  return {
    teams: (): Loadable<readonly Team[]> => {
      const current = account();
      const read = entryRead();
      if (!current || !read || !sameAccount(read.account, current))
        return query.fetchStatus === 'paused'
          ? { t: 'error' }
          : { t: 'loading' };
      if (!read.confirmed) return { t: 'error' };
      return loadableQuery(query, (data) =>
        data.map((team) => ({ name: team.name, ownerId: team.owner_id }))
      );
    },
    refetch: readAgain,
  };
}
