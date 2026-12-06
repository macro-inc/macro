/**
 * @vitest-environment jsdom
 */

import { TraceFlow, useFlow } from '@app/observability/flow';
import { initializeUiOperationTelemetry } from '@app/observability/ui-operation';
import { ThrownResultError } from '@core/util/result';
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@solidjs/testing-library';
import { ImperativeDialogHost } from '@ui';
import {
  afterEach,
  beforeEach,
  describe,
  expect,
  it,
  onTestFinished,
  vi,
} from 'vitest';
import { TeamInviteLinkAcceptance } from './TeamInviteLinkAcceptance';

const state = vi.hoisted(() => ({
  team: undefined as { team_id: string; team_name: string } | undefined,
  teamError: undefined as unknown,
  joinError: undefined as unknown,
  currentTeamId: null as string | null,
  // The page's own read of the viewer's team: still loading, or paused
  // offline before it ran.
  currentTeamLoading: false,
  currentTeamPaused: false,
  join: vi.fn(),
  navigate: vi.fn(),
  // The viewer's billing, read before joining.
  billing: {
    tier: 'free',
    unlimited: false,
    can_manage_billing: true,
  } as { tier: string; unlimited: boolean; can_manage_billing: boolean },
  // Reads subscribe through `track`; a test calls `changed` after editing
  // the state so the page sees the new answer.
  track: () => {},
  changed: () => {},
}));

vi.mock('@core/component/Toast/Toast', () => ({
  toast: { success: vi.fn(), failure: vi.fn() },
}));
vi.mock('@solidjs/router', () => ({ useNavigate: () => state.navigate }));
vi.mock('@queries/auth', () => ({
  fetchAiBillingSummary: async () => state.billing,
}));
vi.mock('@queries/team/invite-link', async () => {
  const { createSignal } = await import('solid-js');
  const [version, setVersion] = createSignal(0);
  state.track = () => version();
  state.changed = () => setVersion((n) => n + 1);
  return {
    useTeamByInviteLinkQuery: () => ({
      get isPending() {
        state.track();
        return !state.team && state.teamError === undefined;
      },
      get error() {
        state.track();
        return state.teamError;
      },
      get data() {
        state.track();
        return state.team;
      },
    }),
    useJoinTeamByInviteLinkMutation: () => ({
      isPending: false,
      get isError() {
        return state.joinError !== undefined;
      },
      get error() {
        return state.joinError;
      },
      mutate: state.join,
    }),
  };
});

vi.mock('@queries/team/teams', () => ({
  useOwnCurrentTeamQuery: () => ({
    get isSuccess() {
      state.track();
      return !state.currentTeamLoading && !state.currentTeamPaused;
    },
    get isLoading() {
      state.track();
      return state.currentTeamLoading;
    },
    get data() {
      state.track();
      return state.currentTeamId === null
        ? null
        : { team: { id: state.currentTeamId } };
    },
  }),
}));

beforeEach(() => {
  state.team = undefined;
  state.currentTeamId = null;
  state.currentTeamLoading = false;
  state.currentTeamPaused = false;
  state.teamError = undefined;
  state.joinError = undefined;
  state.join.mockReset();
  state.billing = { tier: 'free', unlimited: false, can_manage_billing: true };
  // Closing a dialog restores the page's scroll, which jsdom doesn't implement.
  vi.spyOn(window, 'scrollTo').mockImplementation(() => {});
});

afterEach(cleanup);

describe('TeamInviteLinkAcceptance', () => {
  it('names the team and joins it with the link token', async () => {
    state.team = { team_id: 'team-1', team_name: 'Acme' };
    render(() => <TeamInviteLinkAcceptance token="abc-123" />);

    expect(screen.getByRole('heading', { name: 'Join Acme' })).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Join Team' }));

    await waitFor(() =>
      expect(state.join).toHaveBeenCalledWith({ token: 'abc-123' })
    );
  });

  it.each([
    [
      'team-paid seat',
      { tier: 'max', unlimited: false, can_manage_billing: false },
    ],
    [
      'unlimited access',
      { tier: 'max', unlimited: true, can_manage_billing: true },
    ],
  ])('joins without a warning for %s', async (_name, billing) => {
    state.team = { team_id: 'team-1', team_name: 'Acme' };
    state.billing = billing;
    render(() => (
      <>
        <TeamInviteLinkAcceptance token="abc-123" />
        <ImperativeDialogHost />
      </>
    ));

    fireEvent.click(screen.getByRole('button', { name: 'Join Team' }));

    await waitFor(() => expect(state.join).toHaveBeenCalledOnce());
    expect(screen.queryByText(/Joining ends your/)).toBeNull();
  });

  it.each([
    ['Join team', true],
    ['Cancel', false],
  ])(
    'warns that joining ends a personal plan, then %s',
    async (choice, joins) => {
      state.team = { team_id: 'team-1', team_name: 'Acme' };
      state.billing = {
        tier: 'premium',
        unlimited: false,
        can_manage_billing: true,
      };
      render(() => (
        <>
          <TeamInviteLinkAcceptance token="abc-123" />
          <ImperativeDialogHost />
        </>
      ));

      fireEvent.click(screen.getByRole('button', { name: 'Join Team' }));
      expect(
        await screen.findByText('Joining ends your Pro plan')
      ).toBeTruthy();
      expect(
        screen.getByText(/When you join Acme, your personal Pro plan ends/)
      ).toBeTruthy();
      expect(state.join).not.toHaveBeenCalled();

      fireEvent.click(screen.getByRole('button', { name: choice }));
      await waitFor(() =>
        expect(screen.queryByText('Joining ends your Pro plan')).toBeNull()
      );
      await waitFor(() =>
        expect(state.join).toHaveBeenCalledTimes(joins ? 1 : 0)
      );
    }
  );

  it('opens one warning and sends one join for a double click', async () => {
    state.team = { team_id: 'team-1', team_name: 'Acme' };
    state.billing = {
      tier: 'premium',
      unlimited: false,
      can_manage_billing: true,
    };
    render(() => (
      <>
        <TeamInviteLinkAcceptance token="abc-123" />
        <ImperativeDialogHost />
      </>
    ));

    const join = screen.getByRole('button', { name: 'Join Team' });
    fireEvent.click(join);
    fireEvent.click(join);
    expect(
      await screen.findAllByText('Joining ends your Pro plan')
    ).toHaveLength(1);

    fireEvent.click(screen.getByRole('button', { name: 'Join team' }));
    await waitFor(() => expect(state.join).toHaveBeenCalledOnce());
    expect(screen.queryAllByText('Joining ends your Pro plan')).toHaveLength(0);
  });

  it('explains a link that was reset or turned off', () => {
    state.teamError = new ThrownResultError([
      { code: 'NOT_FOUND', message: 'Resource not found' },
    ]);
    render(() => <TeamInviteLinkAcceptance token="abc-123" />);

    expect(
      screen.getByRole('heading', { name: 'Invite Link Not Valid' })
    ).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Join Team' })).toBeNull();
  });

  it('keeps a loaded team joinable when a refetch fails', () => {
    state.team = { team_id: 'team-1', team_name: 'Acme' };
    state.teamError = new ThrownResultError([
      { code: 'NETWORK_ERROR', message: 'Network error occurred' },
    ]);
    render(() => <TeamInviteLinkAcceptance token="abc-123" />);

    expect(screen.getByRole('button', { name: 'Join Team' })).toBeTruthy();
  });

  it("doesn't call a link invalid when it only failed to load", () => {
    state.teamError = new ThrownResultError([
      { code: 'NETWORK_ERROR', message: 'Network error occurred' },
    ]);
    render(() => <TeamInviteLinkAcceptance token="abc-123" />);

    expect(
      screen.getByRole('heading', { name: "Couldn't Load Invite" })
    ).toBeTruthy();
  });

  it('tells users on another team to leave it first', () => {
    state.team = { team_id: 'team-1', team_name: 'Acme' };
    state.joinError = new ThrownResultError([
      { code: 'CONFLICT', message: 'Resource conflict' },
    ]);
    render(() => <TeamInviteLinkAcceptance token="abc-123" />);

    expect(
      screen.getByRole('heading', { name: 'Already on Another Team' })
    ).toBeTruthy();
  });

  it('tells someone already on the linked team instead of asking them to join', () => {
    state.team = { team_id: 'team-1', team_name: 'Acme' };
    state.currentTeamId = 'team-1';
    render(() => <TeamInviteLinkAcceptance token="abc-123" />);

    expect(
      screen.getByRole('heading', { name: 'Already on Team Acme' })
    ).toBeTruthy();
    expect(screen.queryByRole('button', { name: 'Join Team' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Go to Home' }));
    expect(state.navigate).toHaveBeenCalledWith('/');
  });

  it('waits for its own read before telling someone they already joined', () => {
    state.team = { team_id: 'team-1', team_name: 'Acme' };
    state.currentTeamId = 'team-1';
    state.currentTeamLoading = true;
    render(() => <TeamInviteLinkAcceptance token="abc-123" />);

    expect(screen.getByRole('status', { name: 'Loading invite' })).toBeTruthy();
    expect(
      screen.queryByRole('heading', { name: 'Already on Team Acme' })
    ).toBeNull();
  });

  it('offers to join when its read can’t run, as offline', () => {
    state.team = { team_id: 'team-1', team_name: 'Acme' };
    state.currentTeamId = 'team-1';
    state.currentTeamPaused = true;
    render(() => <TeamInviteLinkAcceptance token="abc-123" />);

    expect(screen.getByRole('button', { name: 'Join Team' })).toBeTruthy();
    expect(
      screen.queryByRole('heading', { name: 'Already on Team Acme' })
    ).toBeNull();
  });

  it('names a link that was turned off while the viewer’s team still loads', () => {
    state.teamError = new ThrownResultError([
      { code: 'NOT_FOUND', message: 'Not found' },
    ]);
    state.currentTeamLoading = true;
    render(() => <TeamInviteLinkAcceptance token="abc-123" />);

    expect(
      screen.getByRole('heading', { name: 'Invite Link Not Valid' })
    ).toBeTruthy();
  });

  it('times the wait for the viewer’s team in the page’s view trace', () => {
    state.team = { team_id: 'team-1', team_name: 'Acme' };
    state.currentTeamId = 'team-1';
    state.currentTeamLoading = true;
    const { waited } = renderInViewTrace();

    expect(waited.get('team_invite.link.waited')).toBe(false);
    expect(waited.get('team_invite.membership.waited')).toBe(true);
  });

  it('keeps the view trace open from the link’s read to the viewer’s team', async () => {
    state.currentTeamLoading = true;
    const view = renderInViewTrace();
    // The view's own mount hold lets go a microtask after mounting.
    await Promise.resolve();
    expect(view.settled()).toBe(false);

    state.team = { team_id: 'team-1', team_name: 'Acme' };
    state.changed();
    expect(screen.getByRole('status', { name: 'Loading invite' })).toBeTruthy();
    expect(view.settled()).toBe(false);

    state.currentTeamLoading = false;
    state.changed();
    expect(screen.getByRole('button', { name: 'Join Team' })).toBeTruthy();
    expect(view.settled()).toBe(true);
  });

  it('doesn’t time the viewer’s team behind a link that was turned off', () => {
    state.teamError = new ThrownResultError([
      { code: 'NOT_FOUND', message: 'Not found' },
    ]);
    state.currentTeamLoading = true;
    const { waited } = renderInViewTrace();

    expect(
      screen.getByRole('heading', { name: 'Invite Link Not Valid' })
    ).toBeTruthy();
    expect(waited.get('team_invite.membership.waited')).toBe(false);
  });

  it('still offers to join a member of another team', () => {
    state.team = { team_id: 'team-1', team_name: 'Acme' };
    state.currentTeamId = 'team-2';
    render(() => <TeamInviteLinkAcceptance token="abc-123" />);

    expect(screen.getByRole('heading', { name: 'Join Acme' })).toBeTruthy();
  });
});

/**
 * Renders the page inside its route's view trace. `waited` holds each
 * phase's `waited` attribute: true for a phase the view waited on, false for
 * one that was ready when the view reached it. `settled` says whether the
 * view's span has finished.
 */
function renderInViewTrace() {
  const disposeTelemetry = initializeUiOperationTelemetry();
  onTestFinished(disposeTelemetry);
  const waited = new Map<string, unknown>();
  let settled = false;
  function RecordWaits() {
    const span = useFlow().span;
    const setAttr = span.setAttr.bind(span);
    vi.spyOn(span, 'setAttr').mockImplementation((key, value) => {
      setAttr(key, value);
      if (key.endsWith('.waited')) waited.set(key, value);
      // Set once, as the view's last hold is released.
      if (key === 'flow.phase_count') settled = true;
    });
    return null;
  }
  render(() => (
    <TraceFlow name="view.team-invite">
      <RecordWaits />
      <TeamInviteLinkAcceptance token="abc-123" />
    </TraceFlow>
  ));
  return { waited, settled: () => settled };
}
