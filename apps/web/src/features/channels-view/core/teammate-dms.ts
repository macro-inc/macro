import type { ChannelEntity } from '@app/features/entity/types/entity';

/** Who a DM is with, as far as Chat's lists are concerned. */
export type ChatDmPartners = {
  viewerId: string | undefined;
  /** The team's agent teammates, whose DMs the Macro mates section lists. */
  teammateIds: ReadonlySet<string>;
  /** A removed agent teammate: an agent account that was deactivated. */
  isRemovedAgent: (userId: string) => boolean;
};

/**
 * The other participant of a one-to-one conversation: exactly two
 * participants, the viewer one of them.
 */
export function oneToOnePartnerId(
  participantIds: readonly string[],
  viewerId: string | undefined
): string | undefined {
  if (!viewerId || participantIds.length !== 2) return undefined;
  if (!participantIds.includes(viewerId)) return undefined;
  return participantIds.find((userId) => userId !== viewerId);
}

/**
 * The other participant of the viewer's 1:1 DM; undefined for any other
 * conversation. A DM with an agent teammate is one whose partner is one of
 * the team's agent teammates: every view decides it from this.
 */
export function dmPartnerId(
  channel: Pick<ChannelEntity, 'channelType' | 'participantIds'>,
  viewerId: string | undefined
): string | undefined {
  if (channel.channelType !== 'direct_message') return undefined;
  return oneToOnePartnerId(channel.participantIds ?? [], viewerId);
}

/**
 * Whether Chat's conversation lists show a conversation: not a DM with one of
 * the team's agent teammates (Chat's Macro mates section lists those), nor
 * with a removed one (listed nowhere).
 */
export function listedInChat(
  channel: Pick<ChannelEntity, 'channelType' | 'participantIds'>,
  partners: ChatDmPartners
): boolean {
  const partner = dmPartnerId(channel, partners.viewerId);
  if (!partner) return true;
  return !(
    partners.teammateIds.has(partner) || partners.isRemovedAgent(partner)
  );
}

/** The Direct messages section's groups, in order: the viewer's team, then
 * everyone else. */
export const DIRECT_MESSAGE_GROUPS = ['team', 'external'] as const;

export type DirectMessageGroup = (typeof DIRECT_MESSAGE_GROUPS)[number];

/** Whether a section key names a Direct messages group. */
export function isDirectMessageGroupKey(
  key: string
): key is `direct_messages:${DirectMessageGroup}` {
  return key === 'direct_messages:team' || key === 'direct_messages:external';
}

/** A DM as grouping reads it: who is in it, and whether anyone wrote in it. */
export type GroupedDirectMessage = Pick<
  ChannelEntity,
  'channelType' | 'participantIds'
> & {
  hasMessages: boolean;
};

/**
 * The Direct messages group a DM is listed in, or undefined for one listed in
 * neither. A DM is Team when the other person is on the viewer's team roster
 * (`teamMemberIds`, lowercased ids), and External otherwise: people with no
 * Macro account and DMs whose other person can't be named included. External
 * leaves out DMs nobody has written in, which earlier releases opened with
 * contacts on their own; Team keeps them, since joining a team opens an empty
 * DM with each teammate.
 */
export function directMessageGroup(
  dm: GroupedDirectMessage,
  viewerId: string | undefined,
  teamMemberIds: ReadonlySet<string>
): DirectMessageGroup | undefined {
  const partner = dmPartnerId(dm, viewerId);

  if (partner && teamMemberIds.has(partner.toLowerCase())) return 'team';

  return dm.hasMessages ? 'external' : undefined;
}
