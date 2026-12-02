import { agentDrafts } from '@app/features/agent-creator/primitives/agent-drafts';
import type { ChannelEntity } from '@app/features/entity/types/entity';
import { t } from '@app/lib/i18n';

/**
 * The agents being invited, as DMs at the top of the list: each is named as
 * its creator's name field reads, as it is typed.
 */
export function agentDraftChannels(): ChannelEntity[] {
  return agentDrafts().map((draft) => ({
    type: 'channel',
    id: draft.id,
    name: draft.name.trim() || t('agentCreator.namePlaceholder'),
    ownerId: '',
    channelType: 'direct_message',
    participantIds: [],
    isParticipant: true,
  }));
}
