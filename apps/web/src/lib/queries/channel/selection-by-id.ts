import type { ChannelEntity } from '@entity/types/entity';
import { ChannelDetailSoupDocument } from '@service-storage/graphql/generated/graphql';
import { fetchGraphqlSoupRecords } from '@service-storage/graphql-soup-fetch';
import { buildGraphqlEntitySoupInput } from '../soup/graphql/entity-input';
import { graphqlSoupEntity } from '../soup/graphql/soup-entity';

/** Resolve an uncached favorite with membership and its complete unread edge. */
export async function fetchChannelSelectionById(
  channelId: string
): Promise<ChannelEntity> {
  const input = buildGraphqlEntitySoupInput('CHANNEL', channelId);
  if (!input) throw new Error('Invalid channel selection');
  const page = await fetchGraphqlSoupRecords(
    ChannelDetailSoupDocument,
    { input },
    { requestPolicy: 'network-only', allowOfflineFallback: false }
  );
  const record = page.items.find(
    (record) =>
      record.__typename === 'GraphqlSoupChannel' && record.id === channelId
  );
  if (!record) throw new Error('Conversation is unavailable');
  const channel = graphqlSoupEntity(record);
  if (channel?.type !== 'channel') throw new Error('Invalid channel selection');
  return channel;
}
