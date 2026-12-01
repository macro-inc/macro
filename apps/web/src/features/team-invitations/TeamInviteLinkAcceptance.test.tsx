/**
 * @vitest-environment jsdom
 */

import { TraceFlow, useFlow } from '@app/observability/flow';
import { initializeUiOperationTelemetry } from '@app/observability/ui-operation';
import { ThrownResultError } from '@core/util/result';
import { cleanup, fireEvent, render, screen } from '@solidjs/testing-library';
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
  // The viewer's team: not read yet, or read and being read again.
  currentTeamLoading: false,
  currentTeamFetching: false,
  // Whether this page's own read of the viewer's team has landed; offline,
  // the read pauses and the cached team stays.
  currentTeamReadHere: true,
  join: vi.fn(),
  navigate: vi.fn(),
}));

vi.mock('@core/component/Toast/Toast', () => ({
  toast: { success: vi.fn(), failure: vi.fn() },
}));
vi.mock('@solidjs/router', () => ({ useNavigate: () => state.navigate }));
vi.mock('@queries/team/invite-link', () => ({
  useTeamByInviteLinkQuery: () => ({
    get isPending() {
      return !state.team && state.teamError === undefined;
    },
    get error() {
      return state.teamError;
    },
    get data() {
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
}));

vi.mock('@queries/team/teams', () => ({
  useFreshCurrentTeamQuery: () => ({
    get isSuccess() {
      return !state.currentTeamLoading;
    },
    get isLoading() {
      return state.currentTeamLoading;
    },
    get isFetching() {
      return state.currentTeamLoading || state.currentTeamFetching;
    },
    get isFetchedAfterMount() {
      return state.currentTeamReadHere && !state.currentTeamFetching;
    },
    get data() {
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
  state.currentTeamFetching = false;
  state.currentTeamReadHere = true;
  state.teamError = undefined;
  state.joinError = undefined;
  state.join.mockReset();
});

afterEach(cleanup);

describe('TeamInviteLinkAcceptance', () => {
  it('names the team and joins it with the link token', () => {
    state.team = { team_id: 'team-1', team_name: 'Acme' };
    render(() => <TeamInviteLinkAcceptance token="abc-123" />);

    expect(screen.getByRole('heading', { name: 'Join Acme' })).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Join Team' }));

    expect(state.join).toHaveBeenCalledWith({ token: 'abc-123' });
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

  it('waits for a new read before telling someone they already joined', () => {
    state.team = { team_id: 'team-1', team_name: 'Acme' };
    state.currentTeamId = 'team-1';
    state.currentTeamFetching = true;
    render(() => <TeamInviteLinkAcceptance token="abc-123" />);

    expect(screen.getByRole('status', { name: 'Loading invite' })).toBeTruthy();
    expect(
      screen.queryByRole('heading', { name: 'Already on Team Acme' })
    ).toBeNull();
  });

  it('offers to join when the new read can’t run, as offline', () => {
    state.team = { team_id: 'team-1', team_name: 'Acme' };
    state.currentTeamId = 'team-1';
    state.currentTeamReadHere = false;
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
    state.currentTeamFetching = true;
    const waited = renderInViewTrace();

    expect(waited.get('team_invite.link.waited')).toBe(false);
    expect(waited.get('team_invite.membership.waited')).toBe(true);
  });

  it('doesn’t time the viewer’s team behind a link that was turned off', () => {
    state.teamError = new ThrownResultError([
      { code: 'NOT_FOUND', message: 'Not found' },
    ]);
    state.currentTeamLoading = true;
    const waited = renderInViewTrace();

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
 * Renders the page inside its route's view trace and returns each phase's
 * `waited` attribute: true for a phase the view waited on, false for one
 * that was ready when the view reached it.
 */
function renderInViewTrace() {
  const disposeTelemetry = initializeUiOperationTelemetry();
  onTestFinished(disposeTelemetry);
  const waited = new Map<string, unknown>();
  function RecordWaits() {
    const span = useFlow().span;
    const setAttr = span.setAttr.bind(span);
    vi.spyOn(span, 'setAttr').mockImplementation((key, value) => {
      setAttr(key, value);
      if (key.endsWith('.waited')) waited.set(key, value);
    });
    return null;
  }
  render(() => (
    <TraceFlow name="view.team-invite">
      <RecordWaits />
      <TeamInviteLinkAcceptance token="abc-123" />
    </TraceFlow>
  ));
  return waited;
}
