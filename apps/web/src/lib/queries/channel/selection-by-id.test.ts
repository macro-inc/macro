import type { ChannelEntity } from '@entity/types/entity';
import type { WithNotification } from '@entity/types/notification';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const fetchRecords = vi.hoisted(() => vi.fn());
const mapEntity = vi.hoisted(() => vi.fn());
vi.mock('@service-storage/graphql-soup-fetch', () => ({
  fetchGraphqlSoupRecords: fetchRecords,
}));
vi.mock('../soup/graphql/soup-entity', () => ({
  graphqlSoupEntity: mapEntity,
}));

import { fetchChannelSelectionById } from './selection-by-id';

const channelRecord = (id: string, notifications: unknown[] = []) => ({
  __typename: 'GraphqlSoupChannel',
  id,
  notifications,
});

describe('uncached channel selection', () => {
  beforeEach(() => vi.clearAllMocks());
  it.each([true, false])(
    'loads uncached channel membership (%s) and the complete notification edge together',
    async (isParticipant) => {
      const notifications = [{ id: 'older-mention' }, { id: 'reply' }];
      const record = channelRecord('channel', notifications);
      fetchRecords.mockResolvedValue({
        // A row of another type with the same id is never the channel.
        items: [{ __typename: 'GraphqlSoupChat', id: 'channel' }, record],
        nextCursor: null,
      });
      const mapped: WithNotification<ChannelEntity> = {
        type: 'channel',
        id: 'channel',
        name: 'Channel',
        ownerId: 'owner',
        channelType: 'private',
        isParticipant,
        notifications: () => [],
      };
      mapEntity.mockReturnValue(mapped);
      const full = await fetchChannelSelectionById('channel');
      expect(full).toBe(mapped);
      expect(mapEntity).toHaveBeenCalledTimes(1);
      expect(mapEntity).toHaveBeenCalledWith(record);
      expect(full.unreadNotifications).toBeUndefined();
      expect(fetchRecords).toHaveBeenCalledWith(
        expect.anything(),
        {
          input: expect.objectContaining({
            initial: expect.objectContaining({
              limit: 1,
              filters: expect.objectContaining({
                channelFilter: { literal: { channelId: 'channel' } },
              }),
            }),
          }),
        },
        { requestPolicy: 'network-only', allowOfflineFallback: false }
      );
    }
  );

  it('rejects an absent channel rather than constructing a partial selection', async () => {
    fetchRecords.mockResolvedValue({
      items: [channelRecord('other')],
      nextCursor: null,
    });
    await expect(fetchChannelSelectionById('channel')).rejects.toThrow(
      'Conversation is unavailable'
    );
    expect(mapEntity).not.toHaveBeenCalled();
  });

  it('rejects a channel no view may show', async () => {
    fetchRecords.mockResolvedValue({
      items: [channelRecord('channel')],
      nextCursor: null,
    });
    mapEntity.mockReturnValue(undefined);
    await expect(fetchChannelSelectionById('channel')).rejects.toThrow(
      'Invalid channel selection'
    );
  });

  it('propagates access failures without falling back to cached metadata', async () => {
    const error = new Error('Forbidden');
    fetchRecords.mockRejectedValue(error);
    await expect(fetchChannelSelectionById('channel')).rejects.toBe(error);
  });
});
