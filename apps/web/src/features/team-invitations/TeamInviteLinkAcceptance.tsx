import { toast } from '@core/component/Toast/Toast';
import { thrownResultErrorHasCode } from '@core/util/result';
import {
  useJoinTeamByInviteLinkMutation,
  useTeamByInviteLinkQuery,
} from '@queries/team/invite-link';
import { useCurrentTeamQuery } from '@queries/team/teams';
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
  const currentTeamQuery = useCurrentTeamQuery();
  // Keep the team on screen through a failed refetch; only a link the server
  // says is gone is "not valid".
  const team = () => (teamQuery.isPending ? undefined : teamQuery.data);
  const teamName = () => team()?.team_name ?? '';
  // The viewer's own team, once read; a failed read only means joining
  // decides, as it did before this check.
  const alreadyMember = () => {
    const linked = team();
    if (!linked || currentTeamQuery.isPending) return false;
    return currentTeamQuery.data?.team.id === linked.team_id;
  };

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

  return (
    <Switch>
      <Match when={teamQuery.isPending || currentTeamQuery.isLoading}>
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
