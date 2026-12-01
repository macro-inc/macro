import { usePending } from '@app/observability/flow';
import { toast } from '@core/component/Toast/Toast';
import { thrownResultErrorHasCode } from '@core/util/result';
import {
  useJoinTeamByInviteLinkMutation,
  useTeamByInviteLinkQuery,
} from '@queries/team/invite-link';
import { useFreshCurrentTeamQuery } from '@queries/team/teams';
import { useNavigate } from '@solidjs/router';
import { Match, Show, Switch } from 'solid-js';
import { InviteAction, InviteLoading, InviteMessage } from './invite-card';

/**
 * The page a team's shareable invite link opens, for a signed-in user: names
 * the team and joins it on confirmation. Someone already on that team (back
 * on the link after joining) is told so instead of being asked to join again.
 */
export function TeamInviteLinkAcceptance(props: { token: string }) {
  const navigate = useNavigate();
  const teamQuery = useTeamByInviteLinkQuery(
    () => props.token,
    () => true
  );
  const currentTeamQuery = useFreshCurrentTeamQuery();
  // Keep the team on screen through a failed refetch; only a link the server
  // says is gone is "not valid".
  const team = () => (teamQuery.isPending ? undefined : teamQuery.data);
  const teamName = () => team()?.team_name ?? '';
  // Whether the viewer's own team is the linked one. Only a read made on this
  // page says so: a cached team, read again as the page opens, can predate
  // leaving it, so it holds the page until the new read lands instead of
  // hiding Join. A read that failed, or never ran (paused offline), means
  // joining decides.
  const cachedOnLinkedTeam = () => {
    const linked = team();
    if (!linked || !currentTeamQuery.isSuccess) return false;
    return currentTeamQuery.data?.team.id === linked.team_id;
  };
  const membershipPending = () =>
    currentTeamQuery.isLoading ||
    (currentTeamQuery.isFetching && cachedOnLinkedTeam());
  const alreadyMember = () =>
    currentTeamQuery.isFetchedAfterMount &&
    !currentTeamQuery.isFetching &&
    cachedOnLinkedTeam();
  usePending('team_invite.link', () => teamQuery.isPending);

  const joinMutation = useJoinTeamByInviteLinkMutation({
    onSuccess: (result) => {
      toast.success(
        result.already_member
          ? `You're already on ${teamName()}`
          : `Joined ${teamName()}`
      );
      navigate('/', { replace: true });
    },
  });
  const linkGone = () =>
    thrownResultErrorHasCode(teamQuery.error, 'NOT_FOUND') ||
    thrownResultErrorHasCode(joinMutation.error, 'NOT_FOUND');
  const joinConflict = () =>
    joinMutation.isError &&
    thrownResultErrorHasCode(joinMutation.error, 'CONFLICT');
  // The wait for the viewer's team shows only behind a link that loaded; the
  // trace times exactly that wait, not one hidden behind an answer.
  const waitingOnMembership = () =>
    team() !== undefined &&
    !linkGone() &&
    !joinConflict() &&
    membershipPending();
  usePending('team_invite.membership', waitingOnMembership);

  return (
    <Switch>
      <Match when={teamQuery.isPending}>
        <InviteLoading />
      </Match>
      <Match when={linkGone()}>
        <Outcome
          title="Invite Link Not Valid"
          body="This invite link was reset or turned off. Ask someone on the team for a new one."
        />
      </Match>
      <Match when={joinConflict()}>
        <Outcome
          title="Already on Another Team"
          body="You can be on one team at a time. Leave your current team in Settings to join this one."
        />
      </Match>
      <Match when={!team()}>
        <Outcome
          title="Couldn't Load Invite"
          body="Check your connection and open the link again."
        />
      </Match>
      <Match when={waitingOnMembership()}>
        <InviteLoading />
      </Match>
      <Match when={alreadyMember()}>
        <Outcome
          title={`Already on Team ${teamName()}`}
          body={`You're already a member of ${teamName()}, so there's nothing more to do here.`}
        />
      </Match>
      <Match when={team()}>
        <InviteMessage
          title={`Join ${teamName()}`}
          body={
            <>
              You've been invited to join{' '}
              <span class="text-ink">{teamName()}</span> on Macro.
            </>
          }
        >
          <InviteAction
            label="Join Team"
            pending={joinMutation.isPending}
            disabled={joinMutation.isPending}
            onClick={() => joinMutation.mutate({ token: props.token })}
          />
          <Show when={joinMutation.isError}>
            <p class="text-sm text-failure-ink" role="alert">
              Couldn't join the team. Try again.
            </p>
          </Show>
        </InviteMessage>
      </Match>
    </Switch>
  );
}

function Outcome(props: { title: string; body: string }) {
  const navigate = useNavigate();
  return (
    <InviteMessage title={props.title} body={props.body}>
      <InviteAction label="Go to Home" onClick={() => navigate('/')} />
    </InviteMessage>
  );
}
