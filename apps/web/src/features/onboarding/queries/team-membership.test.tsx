import type { QueryAccount } from '@queries/auth/account-scope';
import { userTeamsQueryOptions } from '@queries/team/teams';
import type { Team } from '@service-auth/generated/schemas/team';
import { cleanup, renderHook, waitFor } from '@solidjs/testing-library';
import {
  onlineManager,
  QueryClient,
  QueryClientProvider,
} from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { afterEach, expect, it, vi } from 'vitest';
import { useOnboardingTeams } from './team-membership';

const fetchTeams = vi.hoisted(() => vi.fn());
vi.mock('@service-auth/client', () => ({
  authServiceClient: { getUserTeams: fetchTeams },
}));

const viewer = vi.hoisted(() => {
  const joiner = { userId: 'macro|joiner@example.com', session: 1 };
  return {
    joiner,
    setAccount: (_account: QueryAccount | undefined) => {},
  };
});
vi.mock('@queries/auth/use-query-account', async () => {
  const { createSignal } = await import('solid-js');
  const [account, setAccount] = createSignal<QueryAccount | undefined>(
    viewer.joiner
  );
  viewer.setAccount = setAccount;
  return { useQueryAccount: () => account };
});

const northwind: Team = {
  id: 'team-1',
  slug: 'northwind',
  name: 'Northwind',
  owner_id: 'macro|owner@example.com',
  allow_non_admin_invites: true,
  crm_enabled: true,
  enterprise: false,
};
const ready = {
  t: 'ready',
  value: [{ name: 'Northwind', ownerId: 'macro|owner@example.com' }],
};
const failure = err([{ code: 'INTERNAL_SERVER_ERROR', message: 'Down' }]);
const client = new QueryClient({
  defaultOptions: { queries: { staleTime: Infinity, retry: false } },
});
const key = userTeamsQueryOptions().queryKey;
afterEach(() => {
  cleanup();
  client.clear();
  fetchTeams.mockReset();
  onlineManager.setOnline(true);
  viewer.setAccount(viewer.joiner);
});

function mountTeams() {
  return renderHook(() => useOnboardingTeams(), {
    wrapper: (props) => (
      <QueryClientProvider client={client}>
        {props.children}
      </QueryClientProvider>
    ),
  }).result;
}

/** A team-list request that answers only when the test says so. */
function heldRead(teams: Team[]) {
  let answer = () => {};
  fetchTeams.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        answer = () => resolve(ok(teams));
      })
  );
  return { answer: () => answer() };
}

it('waits for a fresh list over one cached before a join', async () => {
  client.setQueryData(key, []);
  fetchTeams.mockResolvedValueOnce(ok([northwind]));
  const { teams } = mountTeams();
  expect(teams()).toEqual({ t: 'loading' });
  await waitFor(() => expect(teams()).toEqual(ready));
  expect(fetchTeams).toHaveBeenCalledOnce();
});

it('keeps the confirmed list through a failed background refresh', async () => {
  fetchTeams.mockResolvedValueOnce(ok([northwind]));
  const { teams } = mountTeams();
  await waitFor(() => expect(teams()).toEqual(ready));

  fetchTeams.mockResolvedValueOnce(failure);
  await client.refetchQueries({ queryKey: key });
  expect(client.getQueryState(key)?.status).toBe('error');
  expect(teams()).toEqual(ready);
});

it('replaces a read already in flight instead of joining it', async () => {
  client.setQueryData(key, []);
  const earlier = heldRead([]);
  fetchTeams.mockResolvedValueOnce(ok([northwind]));
  // A read started before the join, still in flight when onboarding opens.
  const earlierRead = client.fetchQuery({
    ...userTeamsQueryOptions(),
    staleTime: 0,
  });
  const { teams } = mountTeams();
  await waitFor(() => expect(teams()).toEqual(ready));
  earlier.answer();
  await earlierRead.catch(() => undefined);
  expect(teams()).toEqual(ready);
  expect(fetchTeams).toHaveBeenCalledTimes(2);
});

it('reads again after a read in flight with nothing cached', async () => {
  // Nothing cached, so TanStack would hand onboarding this earlier read.
  const earlier = heldRead([]);
  fetchTeams.mockResolvedValueOnce(ok([northwind]));
  const earlierRead = client.fetchQuery(userTeamsQueryOptions());
  const { teams } = mountTeams();
  expect(teams()).toEqual({ t: 'loading' });
  earlier.answer();
  await earlierRead;
  await waitFor(() => expect(teams()).toEqual(ready));
  expect(fetchTeams).toHaveBeenCalledTimes(2);
});

it('reads again when another reader cancels the read on entry', async () => {
  client.setQueryData(key, []);
  heldRead([]);
  fetchTeams.mockResolvedValueOnce(ok([northwind]));
  const { teams } = mountTeams();
  await waitFor(() => expect(fetchTeams).toHaveBeenCalledOnce());
  // Cancelling puts the list cached before the join back.
  await client.cancelQueries({ queryKey: key });
  expect(teams()).toEqual({ t: 'loading' });
  await waitFor(() => expect(teams()).toEqual(ready));
  expect(fetchTeams).toHaveBeenCalledTimes(2);
});

it('never stands in a cached list for a failed read on entry', async () => {
  // Possibly another account's, after a sign-in in place.
  client.setQueryData(key, [northwind]);
  fetchTeams.mockResolvedValueOnce(failure);
  const { teams } = mountTeams();
  expect(teams()).toEqual({ t: 'loading' });
  await waitFor(() => expect(teams()).toEqual({ t: 'error' }));
});

it('reports an error when the read on entry fails, until a retry reads it', async () => {
  fetchTeams.mockResolvedValueOnce(failure);
  const { teams, refetch } = mountTeams();
  expect(teams()).toEqual({ t: 'loading' });
  await waitFor(() => expect(teams()).toEqual({ t: 'error' }));

  fetchTeams.mockResolvedValueOnce(ok([northwind]));
  await refetch();
  expect(teams()).toEqual(ready);
});

it('reads again for an account that signs in in place', async () => {
  fetchTeams.mockResolvedValueOnce(ok([northwind]));
  const { teams } = mountTeams();
  await waitFor(() => expect(teams()).toEqual(ready));

  const next = heldRead([]);
  viewer.setAccount({ userId: 'macro|other@example.com', session: 2 });
  expect(teams()).toEqual({ t: 'loading' });
  next.answer();
  await waitFor(() => expect(teams()).toEqual({ t: 'ready', value: [] }));
  expect(fetchTeams).toHaveBeenCalledTimes(2);
});

it('stops waiting while offline and shows the list once back online', async () => {
  onlineManager.setOnline(false);
  fetchTeams.mockResolvedValueOnce(ok([northwind]));
  const { teams } = mountTeams();
  await waitFor(() => expect(teams()).toEqual({ t: 'error' }));
  expect(fetchTeams).not.toHaveBeenCalled();

  onlineManager.setOnline(true);
  await waitFor(() => expect(teams()).toEqual(ready));
});
