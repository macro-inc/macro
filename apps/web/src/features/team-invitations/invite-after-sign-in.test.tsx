// @vitest-environment jsdom

import { cleanup, fireEvent, render } from '@solidjs/testing-library';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

vi.mock('@queries/auth', () => ({
  useUserInfo: () => () => ({
    authenticated: true,
    id: 'macro|joiner@example.com',
  }),
}));
vi.mock('@queries/team/invitations', () => ({
  useUserInvitesQuery: () => ({
    isLoading: false,
    isSuccess: true,
    data: {
      invites: [
        {
          id: 'invite-1',
          team_id: 'team-1',
          team_role: 'member',
          invited_by: 'macro|owner@example.com',
        },
      ],
    },
  }),
  useJoinTeamMutation: () => ({ isPending: false, mutate: () => {} }),
  useRejectInvitationMutation: () => ({ isPending: false, mutate: () => {} }),
}));
vi.mock('@queries/team/teams', () => ({
  useTeamQuery: () => ({ isLoading: false, data: { team: { name: 'Acme' } } }),
  useCurrentTeamQuery: () => ({
    isPending: false,
    isLoading: false,
    data: null,
  }),
  useFreshCurrentTeamQuery: () => ({
    isSuccess: true,
    isLoading: false,
    isFetching: false,
    data: null,
  }),
}));
vi.mock('@queries/team/invite-link', () => ({
  useTeamByInviteLinkQuery: () => ({
    isPending: false,
    error: undefined,
    data: { team_id: 'team-1', team_name: 'Acme' },
  }),
  useJoinTeamByInviteLinkMutation: () => ({
    isPending: false,
    isError: false,
    error: undefined,
    mutate: () => {},
  }),
}));

import {
  createMemoryPaneStore,
  SplitRouter,
  useSolidRouterHistory,
} from '@app/lib/split-router';
import { createTestPolicy } from '@app/lib/split-router/tests/fixtures';
import { paneRoute } from '@app/routes/app-route';
import { authRoute, loginRoute, teamInviteRoute } from '@app/routes/routes';
import { Router, useNavigate } from '@solidjs/router';
import { TeamInviteAcceptance } from './TeamInviteAcceptance';

/** Sign-in, which goes back to the invite it was opened from. */
function SignInPage(props: { returnTo: string }) {
  const navigate = useNavigate();
  return (
    <button
      type="button"
      onClick={() => navigate(props.returnTo, { replace: true })}
    >
      Sign in
    </button>
  );
}

function App(props: { returnTo: string }) {
  return (
    <Router
      base="/app"
      root={() => (
        <SplitRouter.Router
          history={() => useSolidRouterHistory({ base: '/app', mode: 'path' })}
          paneStore={createMemoryPaneStore()}
          policy={createTestPolicy().policy}
          defaultRoute={() => paneRoute({ id: loginRoute.id, params: {} })}
        >
          <SplitRouter.Route definition={authRoute}>
            <SplitRouter.Route
              definition={loginRoute}
              component={() => <SignInPage returnTo={props.returnTo} />}
            />
            <SplitRouter.Route
              definition={teamInviteRoute}
              component={TeamInviteAcceptance}
            />
          </SplitRouter.Route>
        </SplitRouter.Router>
      )}
    />
  );
}

/** Every heading the page ever shows, including ones replaced at once. */
function recordHeadings() {
  const seen: string[] = [];
  const observer = new MutationObserver(() => {
    for (const heading of document.querySelectorAll('h1')) {
      const text = heading.textContent?.trim();
      if (text && !seen.includes(text)) seen.push(text);
    }
  });
  observer.observe(document.body, {
    childList: true,
    subtree: true,
    characterData: true,
  });
  return { seen, stop: () => observer.disconnect() };
}

beforeEach(() => {
  window.history.replaceState(null, '', '/app/login');
});
afterEach(cleanup);

it.each([
  ['an invite link', '/team-invite?link=abc-123', 'Join Acme'],
  ['an emailed invite', '/team-invite?id=invite-1', 'Join Acme'],
])(
  'opens %s after sign-in without first calling it invalid',
  async (_, returnTo, heading) => {
    window.history.replaceState(
      null,
      '',
      `/app/login?redirect=${encodeURIComponent(returnTo)}`
    );
    const view = render(() => <App returnTo={returnTo} />);
    const headings = recordHeadings();

    fireEvent.click(await view.findByRole('button', { name: 'Sign in' }));
    await view.findByRole('heading', { name: heading });
    headings.stop();

    expect(headings.seen).not.toContain('Invalid Invite Link');
  }
);
