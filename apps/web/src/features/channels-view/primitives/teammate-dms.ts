import type { ChannelEntity } from '@app/features/entity/types/entity';
import { useUserId } from '@core/context/user';
import { isAgentAccount, isDeactivatedAccount, tryMacroId } from '@core/user';
import {
  type DirectoryChannel,
  toChannelListItem,
} from '@queries/channel/directory-core';
import { useTeammateIds } from '@queries/team/roster';
import { useCurrentTeamAgents } from '@queries/team-agents/current-team-agents';
import { type Accessor, createMemo } from 'solid-js';
import { sortChannels } from '../core/channel-sort';
import {
  type DirectMessageGroup,
  directMessageGroup,
  type GroupedDirectMessage,
  listedInChat,
} from '../core/teammate-dms';
import {
  type ChannelsDataSource,
  type ChannelsSources,
  deduplicateChannels,
} from '../queries';
import type { ChannelListSort } from '../types';
import { channelHasMessages } from '../utils';

/**
 * Whether Chat lists a conversation. A DM with one of the team's agent
 * teammates lives in the Macro mates section instead, and one with a removed
 * teammate (its account deactivated) is listed nowhere.
 */
export function useListedInChat(): (channel: ChannelEntity) => boolean {
  const { agents } = useCurrentTeamAgents();
  const viewerId = useUserId();
  const teammates = createMemo(
    () => new Set(agents().map((agent) => agent.userId))
  );

  const isRemovedAgent = (userId: string) => {
    const id = tryMacroId(userId);
    return isAgentAccount(id) && isDeactivatedAccount(id);
  };

  return (channel) =>
    listedInChat(channel, {
      viewerId: viewerId(),
      teammateIds: teammates(),
      isRemovedAgent,
    });
}

function listedOnly(
  source: ChannelsDataSource,
  listed: (channel: ChannelEntity) => boolean
): ChannelsDataSource {
  const items = createMemo(() => source.items().filter(listed));
  return { ...source, items };
}

/** Chat's lists of conversations, without those it doesn't list. */
export function chatListSources(
  sources: ChannelsSources,
  listed: (channel: ChannelEntity) => boolean
): ChannelsSources {
  return {
    ...sources,
    direct_messages: listedOnly(sources.direct_messages, listed),
    recents: listedOnly(sources.recents, listed),
  };
}

/** A directory record as Direct messages grouping reads it, with the
 * participants and message the list's own records carry. */
export function groupedDirectMessage(
  record: DirectoryChannel
): GroupedDirectMessage {
  return {
    channelType: record.channelType,
    participantIds: toChannelListItem(record).participants.map(
      (participant) => participant.user_id
    ),
    hasMessages: record.latestNonThreadMessage !== null,
  };
}

/** The ids of the joined DMs listed in `group`, among directory records. */
export function directMessageGroupIds(
  records: readonly DirectoryChannel[],
  group: DirectMessageGroup,
  groupOf: (dm: GroupedDirectMessage) => DirectMessageGroup | undefined
): string[] {
  return records
    .filter(
      (record) =>
        record.isParticipant &&
        record.channelType === 'direct_message' &&
        groupOf(groupedDirectMessage(record)) === group
    )
    .map((record) => record.id);
}

/**
 * How Direct messages splits into Team and External. With a team it lists
 * both; without one, or until the cached roster loads, it is one list
 * (`grouped` false, every group undefined). A DM moves between groups when
 * the roster refreshes.
 */
export function useDirectMessageGroups(enabled: Accessor<boolean>) {
  const viewerId = useUserId();
  const teamMemberIds = useTeammateIds(enabled);
  const grouped = () => enabled() && teamMemberIds().size > 0;
  const groupOf = (dm: GroupedDirectMessage) =>
    grouped() ? directMessageGroup(dm, viewerId(), teamMemberIds()) : undefined;

  return {
    grouped,
    groupOf,
    channelGroupOf: (channel: ChannelEntity) =>
      groupOf({
        channelType: channel.channelType,
        participantIds: channel.participantIds,
        hasMessages: channelHasMessages(channel),
      }),
  };
}

/**
 * A grouped Direct messages list: the listed DMs, then every joined DM in the
 * directory pool, so each group is whole however few pages have loaded.
 */
export function withJoinedDirectMessages(
  listed: readonly ChannelEntity[],
  pool: readonly ChannelEntity[],
  isListed: (channel: ChannelEntity) => boolean,
  sort: ChannelListSort
): ChannelEntity[] {
  return sortChannels(
    deduplicateChannels([
      listed,
      pool.filter(
        (channel) =>
          channel.channelType === 'direct_message' &&
          channel.isParticipant !== false &&
          isListed(channel)
      ),
    ]),
    sort
  );
}
