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

it('reports an error instead of a cached list it could not confirm', async () => {
  client.setQueryData(key, [northwind]);
  fetchTeams.mockResolvedValueOnce(
    err([{ code: 'INTERNAL_SERVER_ERROR', message: 'Offline' }])
  );
  const { teams } = mountTeams();
  expect(teams()).toEqual({ t: 'loading' });
  await waitFor(() => expect(teams()).toEqual({ t: 'error' }));
});
