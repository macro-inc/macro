import { usePending } from '@app/observability/flow';
import { getDisplayName, tryMacroId } from '@core/user';
import { fireAndForget } from '@core/util/fireAndForget';
import { useUserInfo } from '@queries/auth';
import { queryReadyGate } from '@queries/gate';
import {
  useJoinTeamMutation,
  useRejectInvitationMutation,
  useUserInvitesQuery,
} from '@queries/team/invitations';
import { useCurrentTeamQuery, useTeamQuery } from '@queries/team/teams';
import {
  useMatch,
  useNavigate,
  useResolvedPath,
  useSearchParams,
} from '@solidjs/router';
import { createMemo, createSignal, Match, Switch } from 'solid-js';
import { confirmJoiningTeam } from './confirm-join-team';
import {
  InviteAction,
  InviteFrame,
  InviteLoading,
  InviteMessage,
} from './invite-card';
import { TeamInviteLinkAcceptance } from './TeamInviteLinkAcceptance';

export function TeamInviteAcceptance() {
  const [searchParams] = useSearchParams();
  const navigate = useNavigate();
  const userInfo = useUserInfo();
  // Signing in (or any in-app navigation) mounts this page before Solid
  // Router's location shows it, so until then the query is the previous
  // page's and the invite would read as missing. Wait for the location here,
  // and stay landed once it has.
  const invitePath = useResolvedPath(() => '/team-invite');
  const atInvite = useMatch(() => invitePath() ?? '/team-invite');
  const landed = createMemo(
    (alreadyLanded: boolean) => alreadyLanded || atInvite() !== undefined,
    false
  );
  usePending('team_invite.location', () => !landed());

  const inviteId = () => searchParams.id as string | undefined;
  // A team's shareable invite link opens this page with `link` instead of an
  // emailed invite's `id`.
  const inviteLink = () => searchParams.link as string | undefined;

  const invitesQuery = useUserInvitesQuery();

  // Queries are read only once they have data: reading a pending query's data
  // suspends the page frame, which shows the app's background behind it.
  const invite = createMemo(() => {
    const id = inviteId();
    if (!id || !queryReadyGate(invitesQuery)) return undefined;
    return invitesQuery.data.invites.find((inv) => inv.id === id);
  });

  const teamId = createMemo(() => invite()?.team_id ?? '');
  const teamQuery = useTeamQuery(teamId);

  const teamName = createMemo(() =>
    queryReadyGate(teamQuery) ? teamQuery.data?.team.name : undefined
  );

  // If the invite is gone but the user already belongs to a team (e.g. a
  // domain auto-join consumed the invite between clicking the link and
  // landing here), show that instead of "Invite Not Found". Only fetched
  // once the invite lookup has settled without a match — a valid invite
  // never waits on (or triggers) this request.
  const currentTeamQuery = useCurrentTeamQuery(
    () => !!userInfo()?.authenticated && invitesQuery.isSuccess && !invite()
  );
  const currentTeamName = createMemo(() =>
    queryReadyGate(currentTeamQuery)
      ? currentTeamQuery.data?.team.name
      : undefined
  );

  const joinMutation = useJoinTeamMutation({
    onSuccess: () => {
      navigate('/', { replace: true });
    },
  });

  const rejectMutation = useRejectInvitationMutation({
    onSuccess: () => {
      navigate('/', { replace: true });
    },
  });

  // Asking first reads billing and may open a dialog; a second click in the
  // meantime opens no second dialog and sends no second join.
  const [confirming, setConfirming] = createSignal(false);
  const handleAccept = async () => {
    const id = inviteId();
    if (!id || confirming() || joinMutation.isPending) return;
    setConfirming(true);
    try {
      if (!(await confirmJoiningTeam(teamName()))) return;
      joinMutation.mutate({ teamInviteId: id });
    } finally {
      setConfirming(false);
    }
  };

  const handleDecline = () => {
    const id = inviteId();
    if (!id) return;
    rejectMutation.mutate({ teamInviteId: id });
  };

  const handleLogin = () => {
    const id = inviteId();
    const link = inviteLink();
    const returnUrl = link
      ? `/team-invite?link=${encodeURIComponent(link)}`
      : id
        ? `/team-invite?id=${encodeURIComponent(id)}`
        : '/';
    navigate(`/login?redirect=${encodeURIComponent(returnUrl)}`);
  };

  const isLoading = createMemo(
    () =>
      invitesQuery.isLoading ||
      teamQuery.isLoading ||
      (!invite() && currentTeamQuery.isLoading)
  );
  usePending(
    'team_invite.invite',
    () => landed() && !inviteLink() && isLoading()
  );

  return (
    <InviteFrame>
      <Switch>
        <Match when={!landed()}>
          <InviteLoading />
        </Match>
        <Match when={!inviteId() && !inviteLink()}>
          <NoInviteId />
        </Match>

        <Match when={!userInfo()?.authenticated}>
          <UnauthenticatedView onLogin={handleLogin} />
        </Match>

        <Match when={inviteLink()}>
          {(token) => <TeamInviteLinkAcceptance token={token()} />}
        </Match>

        <Match when={isLoading()}>
          <InviteLoading />
        </Match>
        <Match when={!invite() && currentTeamName()}>
          {(name) => <AlreadyOnTeam teamName={name()} />}
        </Match>
        <Match when={!invite()}>
          <InviteNotFound />
        </Match>

        <Match when={invite()}>
          <InviteDetails
            teamName={teamName()}
            role={invite()!.team_role}
            invitedBy={invite()!.invited_by}
            onAccept={() => fireAndForget(handleAccept(), 'team-invite')}
            onDecline={handleDecline}
            isJoining={confirming() || joinMutation.isPending}
            isDeclining={rejectMutation.isPending}
          />
        </Match>
      </Switch>
    </InviteFrame>
  );
}

function GoHome() {
  const navigate = useNavigate();
  return <InviteAction label="Go to Home" onClick={() => navigate('/')} />;
}

function NoInviteId() {
  return (
    <InviteMessage
      title="Invalid Invite Link"
      body="This invite link appears to be invalid or incomplete."
    >
      <GoHome />
    </InviteMessage>
  );
}

function UnauthenticatedView(props: { onLogin: () => void }) {
  return (
    <InviteMessage
      title="You've Been Invited"
      body="Sign in or create an account to view and accept this team invitation."
    >
      <InviteAction label="Sign In to Continue" onClick={props.onLogin} />
    </InviteMessage>
  );
}

function AlreadyOnTeam(props: { teamName: string }) {
  return (
    <InviteMessage
      title={`Already on Team ${props.teamName}`}
      body={
        <>
          You're already a member of{' '}
          <span class="text-ink">{props.teamName}</span>, so there's nothing
          more to do here.
        </>
      }
    >
      <GoHome />
    </InviteMessage>
  );
}

function InviteNotFound() {
  return (
    <InviteMessage
      title="Invite Not Found"
      body="This invitation may have already been accepted, expired, or was sent to a different email address."
    >
      <GoHome />
    </InviteMessage>
  );
}

function InviteDetails(props: {
  teamName: string | undefined;
  role: string;
  invitedBy: string;
  onAccept: () => void;
  onDecline: () => void;
  isJoining: boolean;
  isDeclining: boolean;
}) {
  const displayTeamName = () => props.teamName ?? 'a team';
  const roleDisplay = () => {
    const role = props.role.toLowerCase();
    return role.charAt(0).toUpperCase() + role.slice(1);
  };
  const isDisabled = () => props.isJoining || props.isDeclining;

  const invitedBy = () => getDisplayName(tryMacroId(props.invitedBy));

  return (
    <InviteMessage
      title={`Join ${displayTeamName()}`}
      body={
        <>
          <span class="text-ink">{invitedBy()}</span> has invited you to join as
          a <span class="font-medium text-ink">{roleDisplay()}</span>.
        </>
      }
    >
      <InviteAction
        label="Accept Invitation"
        pending={props.isJoining}
        disabled={isDisabled()}
        onClick={props.onAccept}
      />
      <InviteAction
        label="Decline"
        secondary
        pending={props.isDeclining}
        disabled={isDisabled()}
        onClick={props.onDecline}
      />
    </InviteMessage>
  );
}
