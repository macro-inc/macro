import type { OutsideMember } from '@core/util/member-address-match';
import {
  type CacheHost,
  MAX_RECORD_SELECTION_PAGE_SIZE,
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
  recordKeys: string[],
  options: Parameters<typeof readRecordsByKeys>[3] = {}
): Promise<Map<string, OutsideMember[]>> {
  const records = await readRecordsByKeys(
    cacheHost,
    selectRecords(GraphqlChannelOutsideMembersFragmentDoc),
    recordKeys,
    options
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

const CHANNEL_RECORD_PREFIX = 'GraphqlSoupChannel:';

/** The outside members the cache holds for `channelIds`, by channel id, for
 * the records that have them: the read Cmd+K's rows take, for the channels a
 * typed search found that a list has only the ids of, such as the search
 * service's results. Read in batches the cache accepts, ahead of the lists
 * already on screen. */
export async function readCachedChannelOutsideMembers(
  cacheHost: Pick<CacheHost, 'readRecordsByKeys'>,
  channelIds: readonly string[]
): Promise<Map<string, OutsideMember[]>> {
  const members = new Map<string, OutsideMember[]>();
  for (
    let start = 0;
    start < channelIds.length;
    start += MAX_RECORD_SELECTION_PAGE_SIZE
  ) {
    const byRecordKey = await readOutsideMembers(
      cacheHost,
      channelIds
        .slice(start, start + MAX_RECORD_SELECTION_PAGE_SIZE)
        .map((id) => `${CHANNEL_RECORD_PREFIX}${id}`),
      { priority: 'typed-search' }
    );
    for (const [recordKey, outsideMembers] of byRecordKey)
      members.set(
        recordKey.slice(CHANNEL_RECORD_PREFIX.length),
        outsideMembers
      );
  }
  return members;
}

/** Materializes supplied cached GraphQL channel search hits. */
export async function materializeCachedGraphqlChannels(
  cacheHost: Pick<CacheHost, 'readRecordsByKeys'>,
  documents: SearchDocumentWire[]
): Promise<CachedGraphqlChannel[]> {
  const channelDocuments = documents.filter((document) =>
    document.recordKey.startsWith(CHANNEL_RECORD_PREFIX)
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
