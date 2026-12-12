import type { OutsideMember } from '@core/util/member-address-match';
import {
  type CacheHost,
  readRecordsByKeys,
  type SearchDocumentWire,
  selectRecords,
} from '@graphql-cache/index';
import { normalizeChannelType } from '@queries/soup/graphql/record-fields';
import {
  type GraphqlChannelOutsideMembersFragment,
  GraphqlChannelOutsideMembersFragmentDoc,
  type GraphqlChannelQuickAccessFieldsFragment,
  GraphqlChannelQuickAccessFieldsFragmentDoc,
} from '@service-storage/graphql/generated/graphql';

/** Minimal cached GraphQL channel fields used by Quick Access. */
export type CachedGraphqlChannel = {
  id: string;
  name: string;
  ownerId: string;
  channelType: 'direct_message' | 'private' | 'public' | 'team';
  participantIds: string[];
  createdAt: string;
  updatedAt: string;
  viewedAt?: string;
  interactedAt?: string;
  /** Absent when the record predates the server's list. */
  outsideMembers?: OutsideMember[];
};

/** Each channel's outside members, by record key, for the records that have
 * them: one read of the same keys apart from the channel's other fields,
 * since a record synced before the server sent the list lacks it, and a read
 * selecting it would leave that channel out. */
async function readOutsideMembers(
  cacheHost: Pick<CacheHost, 'readRecordsByKeys'>,
  recordKeys: string[]
): Promise<Map<string, OutsideMember[]>> {
  const records = await readRecordsByKeys(
    cacheHost,
    selectRecords(GraphqlChannelOutsideMembersFragmentDoc),
    recordKeys
  );
  return new Map(
    records.records.map(({ recordKey, record }) => [
      recordKey,
      (record as GraphqlChannelOutsideMembersFragment).outsideMembers.map(
        ({ name, email, domain }) => ({
          name: name ?? null,
          email,
          domain: domain ?? null,
        })
      ),
    ])
  );
}

/** Materializes supplied cached GraphQL channel search hits. */
export async function materializeCachedGraphqlChannels(
  cacheHost: Pick<CacheHost, 'readRecordsByKeys'>,
  documents: SearchDocumentWire[]
): Promise<CachedGraphqlChannel[]> {
  const channelDocuments = documents.filter((document) =>
    document.recordKey.startsWith('GraphqlSoupChannel:')
  );
  if (channelDocuments.length === 0) return [];

  const recordKeys = channelDocuments.map((document) => document.recordKey);
  const [records, outsideMembers] = await Promise.all([
    readRecordsByKeys(
      cacheHost,
      selectRecords(GraphqlChannelQuickAccessFieldsFragmentDoc),
      recordKeys
    ),
    readOutsideMembers(cacheHost, recordKeys),
  ]);

  return records.records.flatMap(({ recordKey, record }) => {
    const channel = record as GraphqlChannelQuickAccessFieldsFragment;
    if (channel.__typename !== 'GraphqlSoupChannel') return [];
    const separator = recordKey.indexOf(':');
    if (separator < 0) return [];

    return [
      {
        id: recordKey.slice(separator + 1),
        name: channel.name ?? '',
        ownerId: channel.ownerId,
        channelType: normalizeChannelType(channel.channelType),
        participantIds: channel.participants.map(({ userId }) => userId),
        createdAt: channel.createdAt,
        updatedAt: channel.updatedAt,
        viewedAt: channel.viewedAt ?? undefined,
        interactedAt: channel.interactedAt ?? undefined,
        outsideMembers: outsideMembers.get(recordKey),
      },
    ];
  });
}

/** Reads the bounded recent channel list used for empty Quick Access menus. */
export async function readCachedGraphqlChannels(
  cacheHost: Pick<CacheHost, 'search' | 'readRecordsByKeys'>,
  limit = 50
): Promise<CachedGraphqlChannel[]> {
  const page = await cacheHost.search({
    profile: 'quick-access-v1',
    buckets: ['channel', 'dm'],
    query: '',
    limit,
  });
  return materializeCachedGraphqlChannels(cacheHost, page.documents);
}
