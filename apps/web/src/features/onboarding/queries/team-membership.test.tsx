import { userTeamsQueryOptions } from '@queries/team/teams';
import { cleanup, renderHook, waitFor } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { ok } from 'neverthrow';
import { type Accessor, createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { useOnboardingTeams } from './team-membership';

const fetchTeams = vi.hoisted(() => vi.fn());
vi.mock('@service-auth/client', () => ({
  authServiceClient: { getUserTeams: fetchTeams },
}));

const team = { name: 'Team', owner_id: 'owner' };
const ready = { t: 'ready', value: [{ name: 'Team', ownerId: 'owner' }] };
const client = new QueryClient({
  defaultOptions: { queries: { staleTime: Infinity, retry: false } },
});
afterEach(() => {
  cleanup();
  client.clear();
});

function mountMembership(userId: Accessor<string>) {
  return renderHook(() => useOnboardingTeams(userId), {
    wrapper: (props) => (
      <QueryClientProvider client={client}>
        {props.children}
      </QueryClientProvider>
    ),
  }).result;
}

it('waits for a fresh team list and retains it after a background refresh fails', async () => {
  const key = userTeamsQueryOptions('viewer').queryKey;
  client.setQueryData(key, []);
  fetchTeams.mockResolvedValueOnce(ok([team]));
  const { teams } = mountMembership(() => 'viewer');
  expect(teams()).toEqual({ t: 'loading' });
  await waitFor(() => expect(teams()).toEqual(ready));

  fetchTeams.mockRejectedValueOnce(new Error('Offline'));
  await client.invalidateQueries({
    queryKey: userTeamsQueryOptions().queryKey,
  });
  expect(client.getQueryState(key)?.status).toBe('error');
  expect(teams()).toEqual(ready);
});

it('waits for the new account’s own membership when identity changes', async () => {
  const [userId, setUserId] = createSignal('first');
  fetchTeams.mockResolvedValueOnce(ok([team])).mockResolvedValueOnce(ok([]));
  const { teams } = mountMembership(userId);
  await waitFor(() => expect(teams()).toEqual(ready));
  client.setQueryData(userTeamsQueryOptions('second').queryKey, []);
  setUserId('second');
  expect(teams()).toEqual({ t: 'loading' });
  await waitFor(() => expect(teams()).toEqual({ t: 'ready', value: [] }));
  expect(client.getQueryData(userTeamsQueryOptions('first').queryKey)).toEqual([
    team,
  ]);
});
