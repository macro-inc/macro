import type { QueryAccount } from '@queries/auth/account-scope';
import { teamKeys } from '@queries/team/keys';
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
    account: (): QueryAccount | undefined => joiner,
    setAccount: (_account: QueryAccount | undefined) => {},
  };
});
vi.mock('@queries/auth/use-query-account', async () => {
  const { createSignal } = await import('solid-js');
  const [account, setAccount] = createSignal<QueryAccount | undefined>(
    viewer.joiner
  );
  viewer.account = account;
  viewer.setAccount = setAccount;
  return { useQueryAccount: () => account };
});
// The app's guard compares with the signed-in account; here, the viewer's.
vi.mock('@queries/auth/account-scope', () => ({
  assertQueryAccount: (account: QueryAccount | undefined) => {
    const current = viewer.account();
    if (
      !account ||
      account.userId !== current?.userId ||
      account.session !== current.session
    )
      throw new Error('Query account changed');
  },
}));

const northwind: Team = {
  id: 'team-1',
  slug: 'northwind',
  name: 'Northwind',
  owner_id: 'macro|owner@example.com',
  allow_non_admin_invites: true,
  crm_enabled: true,
  enterprise: false,
  prevent_completing_blocked_tasks: false,
};
const ready = {
  t: 'ready',
  value: [{ name: 'Northwind', ownerId: 'macro|owner@example.com' }],
};
const failure = err([{ code: 'INTERNAL_SERVER_ERROR', message: 'Down' }]);
const client = new QueryClient({
  defaultOptions: { queries: { retry: false } },
});
const sharedKey = teamKeys.userTeams.queryKey;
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

it('reads the list once on entry, never the list cached before a join', async () => {
  client.setQueryData(sharedKey, []);
  fetchTeams.mockResolvedValueOnce(ok([northwind]));
  const { teams } = mountTeams();
  expect(teams()).toEqual({ t: 'loading' });
  await waitFor(() => expect(teams()).toEqual(ready));
  expect(fetchTeams).toHaveBeenCalledOnce();
});

it('is neither joined nor cancelled by readers of the shared list', async () => {
  // A read of the shared list started before the join, still out.
  const earlier = heldRead([]);
  const earlierRead = client.fetchQuery({
    queryKey: sharedKey,
    queryFn: () => fetchTeams(),
  });
  const entry = heldRead([northwind]);
  const { teams } = mountTeams();
  await waitFor(() => expect(fetchTeams).toHaveBeenCalledTimes(2));
  // Creating a team cancels reads of the shared list.
  await client.cancelQueries({ queryKey: sharedKey });
  earlier.answer();
  await earlierRead.catch(() => undefined);
  expect(teams()).toEqual({ t: 'loading' });
  entry.answer();
  await waitFor(() => expect(teams()).toEqual(ready));
});

it("never shows the previous account's list after a sign-in in place", async () => {
  const first = heldRead([northwind]);
  const { teams } = mountTeams();
  await waitFor(() => expect(fetchTeams).toHaveBeenCalledOnce());

  const second = heldRead([]);
  viewer.setAccount({ userId: 'macro|other@example.com', session: 2 });
  await waitFor(() => expect(fetchTeams).toHaveBeenCalledTimes(2));
  first.answer();
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(teams()).toEqual({ t: 'loading' });

  second.answer();
  await waitFor(() => expect(teams()).toEqual({ t: 'ready', value: [] }));
});

it('reads again for a sign-in in place after the list landed', async () => {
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

it('keeps the list already read through a failed retry', async () => {
  fetchTeams.mockResolvedValueOnce(ok([northwind]));
  const { teams, refetch } = mountTeams();
  await waitFor(() => expect(teams()).toEqual(ready));

  fetchTeams.mockResolvedValueOnce(failure);
  await refetch();
  expect(fetchTeams).toHaveBeenCalledTimes(2);
  expect(teams()).toEqual(ready);
});

it('reports an error when the read fails, until a retry reads it', async () => {
  fetchTeams.mockResolvedValueOnce(failure);
  const { teams, refetch } = mountTeams();
  expect(teams()).toEqual({ t: 'loading' });
  await waitFor(() => expect(teams()).toEqual({ t: 'error' }));

  fetchTeams.mockResolvedValueOnce(ok([northwind]));
  await refetch();
  expect(teams()).toEqual(ready);
});

it('reads again on reconnecting after a failed read', async () => {
  fetchTeams.mockResolvedValueOnce(failure);
  const { teams } = mountTeams();
  await waitFor(() => expect(teams()).toEqual({ t: 'error' }));

  fetchTeams.mockResolvedValueOnce(ok([northwind]));
  onlineManager.setOnline(false);
  onlineManager.setOnline(true);
  await waitFor(() => expect(teams()).toEqual(ready));
});

it('reports an error while offline and reads once back online', async () => {
  onlineManager.setOnline(false);
  fetchTeams.mockResolvedValueOnce(ok([northwind]));
  const { teams } = mountTeams();
  await waitFor(() => expect(teams()).toEqual({ t: 'error' }));
  expect(fetchTeams).not.toHaveBeenCalled();

  onlineManager.setOnline(true);
  await waitFor(() => expect(teams()).toEqual(ready));
});

it('adds a team created here without reading again', async () => {
  fetchTeams.mockResolvedValueOnce(ok([]));
  const { teams, adopter } = mountTeams();
  await waitFor(() => expect(teams()).toEqual({ t: 'ready', value: [] }));

  const mine = { name: 'Mine', ownerId: viewer.joiner.userId };
  await adopter()(mine);
  await waitFor(() => expect(teams()).toEqual({ t: 'ready', value: [mine] }));
  expect(fetchTeams).toHaveBeenCalledOnce();
});

it('keeps a created team over a read that was out before it', async () => {
  fetchTeams.mockResolvedValueOnce(ok([]));
  const { teams, refetch, adopter } = mountTeams();
  await waitFor(() => expect(teams()).toEqual({ t: 'ready', value: [] }));

  const older = heldRead([]);
  const retry = refetch();
  await waitFor(() => expect(fetchTeams).toHaveBeenCalledTimes(2));
  const mine = { name: 'Mine', ownerId: viewer.joiner.userId };
  await adopter()(mine);
  older.answer();
  await retry;
  expect(teams()).toEqual({ t: 'ready', value: [mine] });
});

it("never adds a team the previous account created to the next account's list", async () => {
  fetchTeams.mockResolvedValueOnce(ok([]));
  const { teams, adopter } = mountTeams();
  await waitFor(() => expect(teams()).toEqual({ t: 'ready', value: [] }));

  // The joiner starts creating a team, then another account signs in.
  const adopt = adopter();
  fetchTeams.mockResolvedValueOnce(ok([]));
  viewer.setAccount({ userId: 'macro|other@example.com', session: 2 });
  await waitFor(() => expect(teams()).toEqual({ t: 'ready', value: [] }));

  await adopt({ name: 'Mine', ownerId: viewer.joiner.userId });
  await new Promise((resolve) => setTimeout(resolve, 0));
  expect(teams()).toEqual({ t: 'ready', value: [] });
  expect(fetchTeams).toHaveBeenCalledTimes(2);
});

it('replaces the list after a join, never keeping the one from before it', async () => {
  fetchTeams.mockResolvedValueOnce(ok([]));
  const { teams, replace } = mountTeams();
  await waitFor(() => expect(teams()).toEqual({ t: 'ready', value: [] }));

  const joined = heldRead([northwind]);
  const replacing = replace();
  await waitFor(() => expect(teams()).toEqual({ t: 'loading' }));
  joined.answer();
  await replacing;
  await waitFor(() => expect(teams()).toEqual(ready));

  // A failed read after a join is an error, not the list before it.
  fetchTeams.mockResolvedValueOnce(failure);
  await replace();
  await waitFor(() => expect(teams()).toEqual({ t: 'error' }));
});
