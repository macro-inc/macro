import type { ChannelEntity } from '@app/features/entity/types/entity';

/** Who a DM is with, as far as Chat's lists are concerned. */
export type ChatDmPartners = {
  viewerId: string | undefined;
  /** The team's agent teammates, whose DMs the Agents view lists. */
  teammateIds: ReadonlySet<string>;
  /** A removed agent teammate: an agent account that was deactivated. */
  isRemovedAgent: (userId: string) => boolean;
};

/**
 * Whether Chat lists a conversation: not a DM with one of the team's agent
 * teammates (the Agents view lists those), nor with a removed one (listed
 * nowhere).
 */
export function listedInChat(
  channel: Pick<ChannelEntity, 'channelType' | 'participantIds'>,
  partners: ChatDmPartners
): boolean {
  if (channel.channelType !== 'direct_message') return true;
  return !(channel.participantIds ?? []).some(
    (userId) =>
      userId !== partners.viewerId &&
      (partners.teammateIds.has(userId) || partners.isRemovedAgent(userId))
  );
}
