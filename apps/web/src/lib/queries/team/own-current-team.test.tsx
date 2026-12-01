import { cleanup, render } from '@solidjs/testing-library';
import {
  onlineManager,
  QueryClient,
  QueryClientProvider,
  type UseQueryResult,
} from '@tanstack/solid-query';
import { ok } from 'neverthrow';
import { afterEach, expect, it, vi } from 'vitest';
import { teamKeys } from './keys';
import { useOwnCurrentTeamQuery } from './teams';

const getTeam = vi.hoisted(() => vi.fn());
vi.mock('@service-auth/client', () => ({
  authServiceClient: { getTeam },
}));
vi.mock('@core/context/user', () => ({
  useIsAuthenticated: () => () => true,
  useUserId: () => () => 'macro|viewer@example.com',
}));

type Read = UseQueryResult<unknown>;

/** The viewer's team as the auth service answers it. */
const onTeam = (id: string) => ok({ team: { id } });

afterEach(() => {
  cleanup();
  onlineManager.setOnline(true);
  getTeam.mockReset();
});

function renderRead(client: QueryClient) {
  let read: Read | undefined;
  function Harness() {
    read = useOwnCurrentTeamQuery();
    return null;
  }
  render(() => (
    <QueryClientProvider client={client}>
      <Harness />
    </QueryClientProvider>
  ));
  return () => read!;
}

it('asks the server itself, past a cached team and a read already out', async () => {
  const client = new QueryClient();
  client.setQueryData(teamKeys.currentTeam.queryKey, { team: { id: 'old' } });
  // Another view's read of the shared team, sent before the viewer left it.
  const earlier = Promise.withResolvers<ReturnType<typeof onTeam>>();
  getTeam.mockReturnValueOnce(earlier.promise);
  const shared = client.fetchQuery({
    queryKey: teamKeys.currentTeam.queryKey,
    queryFn: async () => (await getTeam())._unsafeUnwrap(),
    staleTime: 0,
  });
  getTeam.mockResolvedValueOnce(ok(null));

  const read = renderRead(client);
  await vi.waitFor(() => expect(read().isSuccess).toBe(true));

  expect(getTeam).toHaveBeenCalledTimes(2);
  expect(read().data).toBeNull();
  earlier.resolve(onTeam('old'));
  await shared;
  expect(read().data).toBeNull();
  client.clear();
});

it('reports nothing offline, where the read pauses', async () => {
  onlineManager.setOnline(false);
  const client = new QueryClient();
  client.setQueryData(teamKeys.currentTeam.queryKey, { team: { id: 'old' } });

  const read = renderRead(client);
  await Promise.resolve();

  expect(read().isSuccess).toBe(false);
  expect(read().isLoading).toBe(false);
  expect(getTeam).not.toHaveBeenCalled();
  client.clear();
});

it('drops its read when the page closes, so a paused one never goes out', async () => {
  onlineManager.setOnline(false);
  const client = new QueryClient();
  renderRead(client);
  await Promise.resolve();

  cleanup();
  onlineManager.setOnline(true);
  await new Promise((resolve) => setTimeout(resolve, 0));

  expect(getTeam).not.toHaveBeenCalled();
  expect(
    client.getQueryCache().findAll({ queryKey: teamKeys.currentTeamRead._def })
  ).toEqual([]);
  client.clear();
});
