import {
  defineQueryFilters,
  soupInputFromQuery,
} from '@app/features/next-soup/filters/filter-store';
import { fireAndForget } from '@core/util/fireAndForget';
import { isChannelEntity } from '@entity';
import { registerChannelListNotificationRefresh } from '@queries/channel/by-ids';
import { queryReadyGate } from '@queries/gate';
import { useSoupItemsQuery } from '@queries/soup/items';
import { type Accessor, createEffect } from 'solid-js';
import { channelTypesShownBy } from '../../../core/channel-types';

const UNREAD_CHANNEL_FILTERS = defineQueryFilters({
  include: { channelSeen: false, channelIsParticipant: [true] },
});

/** Joined channels with something unseen, newest activity first. */
export const UNREAD_CHANNELS_INPUT = soupInputFromQuery(
  UNREAD_CHANNEL_FILTERS,
  {
    limit: 100,
    sort: { method: 'UPDATED_AT' },
  }
).initial;

/** Read unread membership directly instead of exhausting every collapsed channel list. */
export function useCollapsedUnreadChannels(enabled: Accessor<boolean>) {
  const query = useSoupItemsQuery(
    () => UNREAD_CHANNELS_INPUT,
    () => ({
      enabled: enabled(),
      staleTime: 30_000,
      graphqlProjection: 'channel-list',
    })
  );
  registerChannelListNotificationRefresh(
    query,
    channelTypesShownBy(UNREAD_CHANNEL_FILTERS)
  );
  createEffect(() => {
    if (
      !query.isEnabled ||
      query.isPending ||
      query.isFetching ||
      query.error ||
      query.fetchError ||
      !query.hasNextPage
    )
      return;
    fireAndForget(query.fetchNextPage(), 'channels-collapsed-unread');
  });
  return () =>
    queryReadyGate(query) ? query.data.entities.filter(isChannelEntity) : [];
}
