import {
  agentDrafts,
  forgetAgentDraft,
} from '@app/features/agent-creator/primitives/agent-drafts';
import type { ChannelEntity } from '@app/features/entity/types/entity';
import { t } from '@app/lib/i18n';

/**
 * The agents being invited, as DMs at the top of the list: each is named as
 * its creator's name field reads, as it is typed. Once added, its row opens
 * the agent's DM until `listed` (the DMs the list already has) includes it;
 * a new DM with no message yet can take a while to be listed.
 */
export function agentDraftChannels(
  listed: readonly { id: string }[]
): ChannelEntity[] {
  const listedIds = new Set(listed.map((channel) => channel.id));
  return agentDrafts().flatMap((draft) => {
    if (draft.channelId && listedIds.has(draft.channelId)) return [];
    return [
      {
        type: 'channel',
        id: draft.channelId ?? draft.id,
        name: draft.name.trim() || t('agentCreator.newAgent'),
        ownerId: '',
        channelType: 'direct_message',
        participantIds: [],
        isParticipant: true,
      },
    ];
  });
}

/** Forgets the added drafts whose DMs `listed` now has. */
export function forgetListedAgentDrafts(listed: readonly { id: string }[]) {
  const listedIds = new Set(listed.map((channel) => channel.id));
  for (const draft of agentDrafts()) {
    if (draft.channelId && listedIds.has(draft.channelId))
      forgetAgentDraft(draft.id);
  }
}
