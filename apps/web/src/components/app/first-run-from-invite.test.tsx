// @vitest-environment jsdom

import { cleanup, fireEvent, render, waitFor } from '@solidjs/testing-library';
import { okAsync } from 'neverthrow';
import { createSignal } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const user = vi.hoisted(() => ({
  tutorialComplete: (): boolean => false,
  setTutorialComplete: (_done: boolean) => {},
}));

vi.mock('@queries/auth/user-info', async () => {
  const { createSignal } = await import('solid-js');
  const [done, setDone] = createSignal(false);
  user.tutorialComplete = done;
  user.setTutorialComplete = setDone;
  return {
    useUserInfoQuery: () => ({
      isSuccess: true,
      get data() {
        return {
          authenticated: true,
          id: 'macro|joiner@example.com',
          isAgent: false,
          tutorialComplete: done(),
        };
      },
    }),
  };
});
vi.mock('@core/email-link', () => ({
  initAndStartEmailSync: () => okAsync(undefined),
}));
vi.mock('@core/mobile/isNativeMobilePlatform', () => ({
  isNativeMobilePlatform: () => false,
}));

import { createFlowFinish } from '@app/features/onboarding/primitives/flow-finish';
import {
  createMemoryPaneStore,
  SplitRouter,
  useSolidRouterHistory,
} from '@app/lib/split-router';
import { createTestPolicy } from '@app/lib/split-router/tests/fixtures';
import { paneRoute } from '@app/routes/app-route';
import {
  appRoute,
  authRoute,
  baseRoute,
  homeSplitRoute,
  onboardingRoute,
  teamInviteRoute,
} from '@app/routes/routes';
import {
  Navigate,
  Router,
  useNavigate,
  useSearchParams,
} from '@solidjs/router';
import { useFirstRunSetup } from './FirstRunSetup';

/** Joining from an invite page goes to `/`, as both real invite pages do. */
function InvitePage() {
  const navigate = useNavigate();
  return (
    <button type="button" onClick={() => navigate('/', { replace: true })}>
      Join Team
    </button>
  );
}

/** Home in the app chrome, which sends a first-run user into onboarding. */
function Home() {
  useFirstRunSetup();
  return <p>Home</p>;
}

/** Onboarding's last step, leaving through the real finish workflow. */
function OnboardingPage() {
  const navigate = useNavigate();
  const [params] = useSearchParams();
  const finish = createFlowFinish(
    {
      completeOnboarding: async () => {
        user.setTutorialComplete(true);
        return { t: 'completed' };
      },
      startCheckout: async () => '',
      track: () => {},
      notifyFailure: () => {},
    },
    {
      next: () => (typeof params.next === 'string' ? params.next : undefined),
      onNavigate: (target) => navigate(target, { replace: true }),
      onRedirect: () => 'page-leaving',
    }
  );
  return (
    <button type="button" onClick={() => finish.finishFree()}>
      Continue to workspace
    </button>
  );
}

/** The split router over Solid Router, as `AppRouterView` mounts it. */
function App() {
  return (
    <Router
      base="/app"
      root={() => (
        <SplitRouter.Router
          history={() => useSolidRouterHistory({ base: '/app', mode: 'path' })}
          paneStore={createMemoryPaneStore()}
          policy={createTestPolicy().policy}
          defaultRoute={() => paneRoute({ id: homeSplitRoute.id, params: {} })}
        >
          <SplitRouter.Route
            definition={baseRoute}
            component={() => <Navigate href="/home" />}
          />
          <SplitRouter.Route definition={authRoute}>
            <SplitRouter.Route
              definition={teamInviteRoute}
              component={InvitePage}
            />
            <SplitRouter.Route
              definition={onboardingRoute}
              component={OnboardingPage}
            />
          </SplitRouter.Route>
          <SplitRouter.Route definition={appRoute}>
            <SplitRouter.Route definition={homeSplitRoute} component={Home} />
          </SplitRouter.Route>
        </SplitRouter.Router>
      )}
    />
  );
}

/** Every address the page shows, from `start` on. */
function recordUrls(start: string) {
  const [urls, setUrls] = createSignal([start]);
  const record = () => {
    const url = window.location.pathname + window.location.search;
    if (urls().at(-1) !== url) setUrls([...urls(), url]);
  };
  for (const method of ['pushState', 'replaceState'] as const) {
    const original = window.history[method].bind(window.history);
    vi.spyOn(window.history, method).mockImplementation((...args) => {
      original(...args);
      record();
    });
  }
  return urls;
}

beforeEach(() => {
  sessionStorage.clear();
  user.setTutorialComplete(false);
});
afterEach(() => {
  cleanup();
  vi.restoreAllMocks();
});

it.each([
  ['an invite link', 'link=abc-123'],
  ['an emailed invite', 'id=invite-1'],
])(
  'finishes onboarding after joining by %s in the workspace, never on the invite',
  async (_, query) => {
    const invite = `/app/team-invite?${query}`;
    window.history.replaceState(null, '', invite);
    const urls = recordUrls(invite);
    const view = render(() => <App />);

    fireEvent.click(await view.findByRole('button', { name: 'Join Team' }));
    const finish = await view.findByRole('button', {
      name: 'Continue to workspace',
    });
    await waitFor(() =>
      expect(window.location.pathname).toBe('/app/onboarding')
    );
    expect(new URLSearchParams(window.location.search).get('next')).toBeNull();

    fireEvent.click(finish);
    await view.findByText('Home');
    await waitFor(() => expect(window.location.pathname).toBe('/app/home'));
    expect(urls().slice(1)).not.toContainEqual(
      expect.stringContaining('/team-invite')
    );
  }
);

it('opens the step a lifecycle email links to when the app is opened on it', async () => {
  window.history.replaceState(null, '', '/app/home?step=work');
  render(() => <App />);

  await waitFor(() => expect(window.location.pathname).toBe('/app/onboarding'));
  const params = new URLSearchParams(window.location.search);
  expect(params.get('step')).toBe('work');
  expect(params.get('next')).toBeNull();
});
