import { useUserId } from '@core/context/user';
import { type ChannelThreadEntity, isChannelThreadEntity } from '@entity';
import { useSoupItemsQuery } from '@queries/soup/items';
import { type Accessor, createMemo } from 'solid-js';
import { channelThreadsSoupInput } from '../core/channel-threads-query';

export function useChannelThreadsQuery(
  channelId: Accessor<string | undefined>,
  enabled: Accessor<boolean>
) {
  const userId = useUserId();
  const query = useSoupItemsQuery(
    () => {
      const user = userId();
      return user ? channelThreadsSoupInput(user, channelId()) : undefined;
    },
    () => ({ enabled: enabled(), staleTime: 30_000 })
  );
  // Soup can keep the previous filter's rows as placeholder data while a new
  // filter loads. Another conversation's threads must never show
  // under this one, so placeholder data counts as still loading.
  const isPending = () => query.isLoading || query.isPlaceholderData;
  // Gate the data read on loading so a pending query never suspends the list.
  const threads = createMemo<ChannelThreadEntity[]>(() =>
    query.isEnabled && !isPending()
      ? (query.data?.entities ?? []).filter(
          (entity): entity is ChannelThreadEntity =>
            isChannelThreadEntity(entity) && !entity.deletedAt
        )
      : []
  );

  return { query, threads, isPending };
}
