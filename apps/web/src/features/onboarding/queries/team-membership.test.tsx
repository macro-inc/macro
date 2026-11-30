import { cleanup, render, screen, waitFor } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { createSignal } from 'solid-js';
import { afterEach, expect, it, vi } from 'vitest';
import { useOnboardingTeams } from './team-membership';

const fetchTeams = vi.hoisted(() => vi.fn());
vi.mock('@queries/team/teams', () => ({
  userTeamsQueryOptions: (id: string) => ({
    queryKey: ['teams', id],
    queryFn: fetchTeams,
  }),
}));

afterEach(cleanup);

function Membership(props: { userId: string }) {
  const membership = useOnboardingTeams(() => props.userId);
  return <output>{JSON.stringify(membership.teams())}</output>;
}

it('waits for a fresh team list and retains it after a background refresh fails', async () => {
  const client = new QueryClient({
    defaultOptions: { queries: { staleTime: Infinity, retry: false } },
  });
  client.setQueryData(['teams', 'viewer'], []);
  const read = Promise.withResolvers<{ name: string; owner_id: string }[]>();
  fetchTeams.mockReturnValueOnce(read.promise);
  render(() => (
    <QueryClientProvider client={client}>
      <Membership userId="viewer" />
    </QueryClientProvider>
  ));
  expect(screen.getByRole('status').textContent).toBe(
    JSON.stringify({ t: 'loading' })
  );
  await waitFor(() => expect(fetchTeams).toHaveBeenCalledOnce());
  read.resolve([{ name: 'Team', owner_id: 'owner' }]);
  const ready = JSON.stringify({
    t: 'ready',
    value: [{ name: 'Team', ownerId: 'owner' }],
  });
  await waitFor(() =>
    expect(screen.getByRole('status').textContent).toBe(ready)
  );
  fetchTeams.mockRejectedValueOnce(new Error('Offline'));
  await client.invalidateQueries({ queryKey: ['teams'] });
  await waitFor(() =>
    expect(client.getQueryState(['teams', 'viewer'])?.status).toBe('error')
  );
  expect(screen.getByRole('status').textContent).toBe(ready);
});

it('waits for the new account’s own membership when identity changes', async () => {
  const [userId, setUserId] = createSignal('first');
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  const second = Promise.withResolvers<never[]>();
  fetchTeams
    .mockResolvedValueOnce([{ name: 'Team', owner_id: 'first' }])
    .mockReturnValueOnce(second.promise);
  render(() => (
    <QueryClientProvider client={client}>
      <Membership userId={userId()} />
    </QueryClientProvider>
  ));
  await waitFor(() =>
    expect(screen.getByRole('status').textContent).toContain(
      '"ownerId":"first"'
    )
  );
  setUserId('second');
  expect(screen.getByRole('status').textContent).toBe(
    JSON.stringify({ t: 'loading' })
  );
  second.resolve([]);
  await waitFor(() =>
    expect(screen.getByRole('status').textContent).toBe(
      JSON.stringify({ t: 'ready', value: [] })
    )
  );
});
