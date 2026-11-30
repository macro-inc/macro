import { userTeamsQueryOptions } from '@queries/team/teams';
import type { Team } from '@service-auth/generated/schemas/team';
import { cleanup, renderHook, waitFor } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { afterEach, expect, it, vi } from 'vitest';
import { useOnboardingTeams } from './team-membership';

const fetchTeams = vi.hoisted(() => vi.fn());
vi.mock('@service-auth/client', () => ({
  authServiceClient: { getUserTeams: fetchTeams },
}));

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
const client = new QueryClient({
  defaultOptions: { queries: { staleTime: Infinity, retry: false } },
});
const key = userTeamsQueryOptions().queryKey;
afterEach(() => {
  cleanup();
  client.clear();
  fetchTeams.mockReset();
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

  fetchTeams.mockResolvedValueOnce(
    err([{ code: 'INTERNAL_SERVER_ERROR', message: 'Offline' }])
  );
  await client.refetchQueries({ queryKey: key });
  expect(client.getQueryState(key)?.status).toBe('error');
  expect(teams()).toEqual(ready);
});

it('replaces a read already in flight instead of joining it', async () => {
  client.setQueryData(key, []);
  let finishEarlierRead = () => {};
  fetchTeams.mockImplementationOnce(
    () =>
      new Promise((resolve) => {
        finishEarlierRead = () => resolve(ok([]));
      })
  );
  fetchTeams.mockResolvedValueOnce(ok([northwind]));
  // A read started before the join, still in flight when onboarding opens.
  const earlierRead = client.fetchQuery({
    ...userTeamsQueryOptions(),
    staleTime: 0,
  });
  const { teams } = mountTeams();
  await waitFor(() => expect(teams()).toEqual(ready));
  finishEarlierRead();
  await earlierRead;
  expect(teams()).toEqual(ready);
  expect(fetchTeams).toHaveBeenCalledTimes(2);
});

it('falls back to the cached list when the read on entry fails', async () => {
  client.setQueryData(key, [northwind]);
  fetchTeams.mockResolvedValueOnce(
    err([{ code: 'INTERNAL_SERVER_ERROR', message: 'Offline' }])
  );
  const { teams } = mountTeams();
  expect(teams()).toEqual({ t: 'loading' });
  await waitFor(() => expect(fetchTeams).toHaveBeenCalledOnce());
  await waitFor(() => expect(teams()).toEqual(ready));
});

it('reports an error when the read on entry fails with nothing cached', async () => {
  fetchTeams.mockResolvedValueOnce(
    err([{ code: 'INTERNAL_SERVER_ERROR', message: 'Offline' }])
  );
  const { teams } = mountTeams();
  expect(teams()).toEqual({ t: 'loading' });
  await waitFor(() => expect(teams()).toEqual({ t: 'error' }));
});
