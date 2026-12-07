import { HeaderActionButton } from '@components/app/HeaderActionButton';
import { HeaderActionGroup } from '@components/app/HeaderActionGroup';
import { useUserId } from '@core/context/user';
import UserPlusIcon from '@icon/system/regular/user-plus.svg';
import { useChannelParticipantsQuery } from '@queries/channel/channel-participants';
import { useAddParticipantsMutation } from '@queries/channel/participants';
import { useContactRecipientSource } from '@queries/contacts/recipient-source';
import { useCurrentTeamQuery } from '@queries/team/teams';
import { createSignal, Show, Suspense } from 'solid-js';
import { ChannelInviteModal } from './views/channel-invite-modal';

export function ChannelInviteButton(props: {
  channelId: string;
  channelName: string;
  channelType?: string;
}) {
  const userId = useUserId();
  const participantsQuery = useChannelParticipantsQuery(() => props.channelId);
  const [open, setOpen] = createSignal(false);
  const participants = () =>
    participantsQuery.isSuccess ? (participantsQuery.data ?? []) : [];
  const canInvite = () =>
    (props.channelType === 'team' || props.channelType === 'private') &&
    participants().some((participant) => participant.user_id === userId());

  return (
    <Show when={canInvite()}>
      <HeaderActionGroup label="Sharing">
        <HeaderActionButton
          grouped
          label="Invite"
          icon={
            <UserPlusIcon class="size-3.5 touch:size-6 shrink-0 pointer-events-none" />
          }
          tooltip="Invite people"
          onClick={() => setOpen(true)}
        />
      </HeaderActionGroup>
      <Suspense fallback={null}>
        <Show when={open()}>
          <ChannelInviteDialog
            channelId={props.channelId}
            channelName={props.channelName}
            participantIds={participants().map(
              (participant) => participant.user_id
            )}
            participantsReady={participantsQuery.isSuccess}
            onClose={() => setOpen(false)}
          />
        </Show>
      </Suspense>
    </Show>
  );
}

function ChannelInviteDialog(props: {
  channelId: string;
  channelName: string;
  participantIds: string[];
  participantsReady: boolean;
  onClose: () => void;
}) {
  const teamQuery = useCurrentTeamQuery();
  const addParticipants = useAddParticipantsMutation();
  const team = () => {
    const data = teamQuery.isSuccess ? teamQuery.data : undefined;
    return data
      ? {
          name: data.team.name,
          memberIds: data.members.map((member) => member.user_id),
        }
      : undefined;
  };

  return (
    <ChannelInviteModal
      {...props}
      team={team()}
      teamLoading={teamQuery.isPending}
      teamError={teamQuery.isError}
      createSource={useContactRecipientSource}
      onAdd={(participants) =>
        addParticipants.mutateAsync({
          channelId: props.channelId,
          participants,
        })
      }
    />
  );
}
