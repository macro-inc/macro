import { oneToOnePartnerId } from '@app/features/channels-view/core/teammate-dms';
import { t } from '@app/lib/i18n';
import { useChannelParticipants } from '@channel/use-channel-participants';
import { HeaderActionButton } from '@components/app/HeaderActionButton';
import { useChannel, useChannelType } from '@core/context/channels';
import { useUserId } from '@core/context/user';
import DesktopIcon from '@icon/system/regular/desktop.svg';
import { ChannelType } from '@service-storage/generated/schemas/channelType';
import type { Accessor } from 'solid-js';
import {
  useAgentScreenHarnessId,
  useOpenAgentScreen,
} from './screen-user-action';

/**
 * The computer to offer in a DM's header: the harness of the other
 * participant when they are an agent teammate (a user whose computer names
 * them as `team_agent_user_id`) whose screen the viewer may watch. Works for
 * a team agent's ordinary DM and for a bot DM alike; `undefined` in any other
 * conversation.
 */
export function useDmScreenHarnessId(
  channelId: string
): Accessor<string | undefined> {
  const userId = useUserId();
  const channelType = useChannelType(channelId);
  const channel = useChannel(channelId);
  // An ordinary DM (a team agent is a user) or a bot DM; other conversations
  // never look their participants up for it.
  const participants = useChannelParticipants(() =>
    channelType() === ChannelType.direct_message || channel()?.agentDm != null
      ? channelId
      : ''
  );
  const otherParticipant = () =>
    oneToOnePartnerId(participants.ids(), userId());
  return useAgentScreenHarnessId(otherParticipant);
}

/** Screen, in the header of a DM with an agent teammate (`useDmScreenHarnessId`). */
export function DmScreenButton(props: {
  harnessId: string;
  grouped?: boolean;
}) {
  const openScreen = useOpenAgentScreen();
  return (
    <HeaderActionButton
      grouped={props.grouped}
      label={t('agentScreen.screen')}
      tooltip={t('agentScreen.viewScreen')}
      onClick={() => openScreen(props.harnessId)}
      icon={
        <DesktopIcon class="pointer-events-none size-3.5 shrink-0 touch:size-6" />
      }
    />
  );
}
