import type { IUser } from '@core/user/types';
import { channelParticipantInfo } from '@core/user/util';
import { useChannelParticipantsQuery } from '@queries/channel/channel-participants';
import { queryReadyGate } from '@queries/gate';
import { type Accessor, createMemo } from 'solid-js';

export type ChannelParticipantsData = {
  /** Empty until they load. */
  users: Accessor<IUser[]>;
  ids: Accessor<string[]>;
  /** Whether `users` holds the channel's participants yet. */
  loaded: Accessor<boolean>;
  /** Whether reading them failed with nothing to show; `retry` reads again. */
  failed: Accessor<boolean>;
  retry: () => Promise<void>;
};
export function useChannelParticipants(
  channelId: Accessor<string>
): ChannelParticipantsData {
  const query = useChannelParticipantsQuery(channelId);

  const users = createMemo(() => {
    if (!queryReadyGate(query)) return [];
    return query.data.map(channelParticipantInfo);
  });

  const ids = createMemo(() => {
    if (!queryReadyGate(query)) return [];
    return query.data.map((p) => p.user_id);
  });

  return {
    users,
    ids,
    loaded: () => queryReadyGate(query),
    failed: () => query.isError && !queryReadyGate(query),
    retry: async () => {
      await query.refetch();
    },
  };
}
