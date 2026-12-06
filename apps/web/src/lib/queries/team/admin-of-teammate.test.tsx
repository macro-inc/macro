import { TeamRole } from '@service-auth/generated/schemas/teamRole';
import { cleanup, render } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { afterEach, expect, it, vi } from 'vitest';
import { teamKeys } from './keys';
import { useIsAdminOfTeammate } from './teams';

let viewerId = 'macro|admin@example.com';

vi.mock('@service-auth/client', () => ({ authServiceClient: {} }));
vi.mock('@core/context/user', () => ({
  useIsAuthenticated: () => () => true,
  useUserId: () => () => viewerId,
}));

afterEach(() => {
  cleanup();
  viewerId = 'macro|admin@example.com';
});

function renderCheck(client: QueryClient) {
  let check: ((memberUserId: string) => boolean) | undefined;
  function Harness() {
    check = useIsAdminOfTeammate();
    return null;
  }
  render(() => (
    <QueryClientProvider client={client}>
      <Harness />
    </QueryClientProvider>
  ));
  return (memberUserId: string) => check!(memberUserId);
}

it('only matches members of a team the viewer administers', () => {
  const client = new QueryClient({
    defaultOptions: { queries: { staleTime: Number.POSITIVE_INFINITY } },
  });
  client.setQueryData(teamKeys.currentTeam.queryKey, {
    team: { id: 'team-a' },
    members: [
      { user_id: 'macro|admin@example.com', role: TeamRole.admin },
      { user_id: 'macro|Teammate@Example.com', role: TeamRole.member },
      { user_id: 'macro|member@example.com', role: TeamRole.member },
    ],
  });

  const check = renderCheck(client);
  expect(check('macro|teammate@example.com')).toBe(true);
  expect(check('macro|outsider@example.com')).toBe(false);
  expect(check('')).toBe(false);

  viewerId = 'macro|member@example.com';
  expect(check('macro|teammate@example.com')).toBe(false);
  client.clear();
});
