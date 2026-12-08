import { compareSoupNames } from '@app/features/soup/collection/transforms';
import {
  compareDateAsc,
  compareDateDesc,
  type DateValue,
} from '@core/util/date';
import type { ChannelEntity } from '@entity';
import { match } from 'ts-pattern';
import type {
  ChannelListOrder,
  ChannelsSortGroup,
  ChannelsViewState,
} from '../types';

/**
 * When a channel last moved in the `updated_at` sort. An unread channel holds
 * the place it took when it first went unread: the rail shows only a dot for
 * unread, so a later message moving it up would look like it jumped for no
 * reason. It takes its latest place again once it is read.
 */
function activitySortDate(
  channel: ChannelEntity
): DateValue | null | undefined {
  const oldestUnseen = channel.unreadNotifications
    ?.filter((notification) => notification.state === 'unseen')
    .map((notification) => notification.createdAt)
    .sort(compareDateAsc)[0];
  if (oldestUnseen === undefined) return channel.updatedAt;
  if (!channel.updatedAt) return oldestUnseen;
  return compareDateAsc(oldestUnseen, channel.updatedAt) < 0
    ? oldestUnseen
    : channel.updatedAt;
}

/**
 * A to Z the way Soup's name sort pages channels: by name in ICU root order,
 * then the newest update, then the larger id.
 */
export function compareChannelsByName(
  left: ChannelEntity,
  right: ChannelEntity
): number {
  return (
    compareSoupNames(left.name, right.name) ||
    compareDateDesc(left.updatedAt, right.updatedAt) ||
    compareIdsDesc(left.id, right.id)
  );
}

function compareIdsDesc(left: string, right: string): number {
  if (left === right) return 0;
  return left < right ? 1 : -1;
}

export function sortChannels(
  channels: readonly ChannelEntity[],
  sort: ChannelListOrder
): ChannelEntity[] {
  if (sort === 'name') return channels.slice().sort(compareChannelsByName);
  const sortDate = (channel: ChannelEntity) =>
    match(sort)
      .with('created_at', () => channel.createdAt)
      .with('viewed_at', () => channel.viewedAt)
      .with('updated_at', () => activitySortDate(channel))
      .exhaustive();

  return channels
    .slice()
    .sort((left, right) => compareDateDesc(sortDate(left), sortDate(right)));
}

/**
 * The order a list reads: A to Z when its section is sorted by name,
 * otherwise its timestamp sort.
 */
export function channelListOrder(
  state: Pick<ChannelsViewState, 'sortBy' | 'sectionPreferences'>,
  group: ChannelsSortGroup
): ChannelListOrder {
  if (group !== 'threads' && state.sectionPreferences[group]?.sort === 'name')
    return 'name';
  return state.sortBy[group];
}
