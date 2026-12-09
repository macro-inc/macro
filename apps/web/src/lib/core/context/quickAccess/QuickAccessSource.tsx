import {
  materializeCachedGraphqlCrmCompanies,
  useQuickAccessCrmCompaniesQuery,
  useQuickAccessCrmContactsQuery,
} from '@app/features/crm/crm-search';
import { materializeCachedGraphqlCrmContacts } from '@app/features/crm/record-adapter';
import { readEntityAppearance } from '@app/features/entity-appearance/core/appearance';
import { scheduleToEntity } from '@app/features/routines/queries/entities';
import { useSchedulesQuery } from '@app/features/routines/queries/schedules';
import { itemToSafeName } from '@core/constant/allBlocks';
import {
  useChannelDirectory,
  useDmActivityByUserId,
} from '@core/context/channels';
import { useEmailLinksContext } from '@core/context/emailLinks';
import { deepEqual } from '@core/util/compareUtils';
import type { DateValue } from '@core/util/date';
import { fireAndForget } from '@core/util/fireAndForget';
import { preservePersonOrder } from '@core/util/ordered-window';
import type {
  ChannelEntity,
  CrmCompanyEntity,
  CrmContactEntity,
  DatabaseEntity,
  FormEntity,
  InitiativeEntity,
  SkillEntity,
  SnippetEntity,
} from '@entity';
import type {
  EntityFilterOptions,
  SearchDocumentWire,
} from '@graphql-cache/index';
import { useCachedGraphqlChannelsQuery } from '@queries/channel/channels';
import {
  type CachedGraphqlChannel,
  materializeCachedGraphqlChannels,
} from '@queries/channel/graphql';
import { createContactExclusions } from '@queries/contacts/exclusions';
import { useContactDirectoryScope } from '@queries/contacts/use-directory';
import { createLocalDraftSource } from '@queries/email/local-draft-source';
import {
  createViewerInboxes,
  type EmailViewer,
  localDraftQuickAccessItems,
  materializeCachedEmailItems,
  type ReadViewerInboxes,
} from '@queries/email/quick-access';
import { queryReadyGate } from '@queries/gate';
import { materializeCachedGraphqlHistoryItems } from '@queries/history/graphql';
import {
  type HistoryItem,
  useHistoryQueryWhileRead,
} from '@queries/history/history';
import { materializeCachedGraphqlInitiatives } from '@queries/soup/graphql/initiatives';
import { useQuickAccessAgentSessionsQuery } from '@queries/soup/quick-access-agent-sessions';
import { useQuickAccessInitiativesQuery } from '@queries/soup/quick-access-initiatives';
import { useQuickAccessSkillsQuery } from '@queries/soup/quick-access-skills';
import { useQuickAccessSnippetsQuery } from '@queries/soup/quick-access-snippets';
import { useRecentlyViewedSoupQuery } from '@queries/soup/recently-viewed';
import { useDatabasesQuery } from '@queries/storage/databases';
import { useFormsQuery } from '@queries/storage/forms';
import { subscribeToVisibleCacheChanges } from '@queries/subscribe-to-visible-cache-changes';
import { useTeammateIds } from '@queries/team/roster';
import {
  ACCOUNT_WIDE_REFRESH_INTERVAL_MS,
  intervalWhileRead,
} from '@queries/visible-refresh';
import { crmAccessAllowed } from '@service-storage/crm-access-authority';
import { getGraphqlSoupCacheHost } from '@service-storage/graphql-soup';
import { formatDocumentName } from '@service-storage/util/filename';
import { createLazyMemo } from '@solid-primitives/memo';
import { toDate } from 'date-fns';
import {
  type Accessor,
  createEffect,
  createMemo,
  createRenderEffect,
  createSignal,
  on,
  onCleanup,
} from 'solid-js';
import {
  directoryQuickAccessChannel,
  showsQuickAccessChannel,
} from './channel-rows';
import { deduplicateContactItems, toCrmContactItem } from './crm-contacts';
import {
  documentWithProjectedPermission,
  historyRowsToMaterialize,
  withRefreshedDocumentPermission,
} from './document-permissions';
import {
  filterQuickAccessItems,
  searchQuickAccessItems,
} from './entity-search';
import { createPersonList } from './person-list';
import { createProjectedList, searchRowHost } from './projected-list';
import type {
  Bucket,
  BucketCombination,
  EntityBucket,
  QuickAccessContextValue,
  QuickAccessEntity,
  QuickAccessItem,
  QuickAccessList,
  QuickAccessListOptions,
} from './types';
import { BUCKET_COMBINATIONS } from './types';
import { keepUnchangedRows } from './unchanged-rows';

/**
 * index entry for sorted lists.
 */
type IndexEntry = {
  id: string;
  bucket: Bucket;
  sortTimestamp: number;
};

/**
 * full item and version hash.
 */
type CacheEntry =
  | { item: QuickAccessItem; version: string; channel?: undefined }
  | {
      item: QuickAccessItem;
      version?: undefined;
      /** The row a channel item was built from, compared in place of a version. */
      channel: CachedGraphqlChannel;
    };

function historyItemToEntity(item: HistoryItem): QuickAccessEntity {
  const base = {
    id: item.id,
    name: item.name,
    createdAt: item.createdAt,
    updatedAt: item.updatedAt,
    ownerId: item.ownerId,
    appearance: item.appearance,
  };

  switch (item.type) {
    case 'chat':
      return {
        ...base,
        type: 'chat',
      } as QuickAccessEntity;

    case 'project':
      return {
        ...base,
        type: 'project',
      } as QuickAccessEntity;

    case 'document': {
      const fileType = item.fileType ?? undefined;
      const subType = item.subType ?? undefined;
      const name = formatDocumentName(
        itemToSafeName({
          name: item.rawName ?? item.name,
          type: item.type,
          fileType,
          subType,
        }),
        fileType,
        {
          fullyQualifiedBlockName: true,
        }
      );
      return {
        ...base,
        name,
        type: 'document',
        fileType,
        subType: item.subType,
        viewerPermission: item.viewerPermission,
        properties: item.properties,
      } as QuickAccessEntity;
    }

    default:
      return {
        ...base,
        type: 'document',
      } as QuickAccessEntity;
  }
}

function channelToEntity(channel: CachedGraphqlChannel): ChannelEntity {
  return {
    type: 'channel',
    id: channel.id,
    name: channel.name,
    ownerId: channel.ownerId,
    channelType: channel.channelType,
    participantIds: channel.participantIds,
    createdAt: channel.createdAt,
    updatedAt: channel.updatedAt,
    viewedAt: channel.viewedAt,
    interactedAt: channel.interactedAt,
  };
}

/**
 * Determines the bucket for a history item.
 */
function getBucketForHistoryItem(item: HistoryItem): EntityBucket {
  switch (item.type) {
    case 'chat':
      return 'chat';
    case 'project':
      return 'project';
    case 'document': {
      if (item.subType?.type === 'task') return 'task';
      if (item.subType?.type === 'snippet') return 'snippet';
      if (item.subType?.type === 'skill') return 'skill';
      if (item.fileType === 'md') return 'note';
      return 'document';
    }
    default:
      return 'document';
  }
}

function getEntitySearchText(entity: QuickAccessEntity): string {
  return entity.name;
}

function toTimestamp(value: DateValue | null | undefined): number {
  if (value == null) return 0;
  return toDate(value).getTime();
}

function latestDate<T extends DateValue>(
  a: T | null | undefined,
  b: T | null | undefined
): T | undefined {
  return (toTimestamp(a) > toTimestamp(b) ? a : b) ?? undefined;
}

function channelToQuickAccessItem(
  channel: CachedGraphqlChannel
): QuickAccessItem {
  const bucket: Bucket =
    channel.channelType === 'direct_message' ? 'dm' : 'channel';
  return {
    kind: 'entity',
    id: channel.id,
    bucket,
    searchText: channel.name,
    sortTimestamp:
      toTimestamp(channel.viewedAt) || toTimestamp(channel.updatedAt),
    timestamps: {
      viewedAt: channel.viewedAt,
      updatedAt: channel.updatedAt,
      createdAt: channel.createdAt,
    },
    data: channelToEntity(channel),
  };
}

function initiativeToQuickAccessItem(
  initiative: InitiativeEntity,
  viewedAt: DateValue | null | undefined
): QuickAccessItem {
  return {
    kind: 'entity',
    id: initiative.id,
    bucket: 'initiative',
    searchText: initiative.name,
    sortTimestamp: toTimestamp(viewedAt) || toTimestamp(initiative.updatedAt),
    timestamps: {
      viewedAt,
      updatedAt: initiative.updatedAt,
      createdAt: initiative.createdAt,
    },
    data: { ...initiative, viewedAt },
  };
}

function equalActivityMaps(
  previous: Map<string, DateValue>,
  next: Map<string, DateValue>
): boolean {
  if (previous.size !== next.size) return false;
  for (const [id, value] of previous) {
    if (!next.has(id)) return false;
    if (toTimestamp(value) !== toTimestamp(next.get(id))) return false;
  }
  return true;
}

function getHistoryItemVersion(
  item: HistoryItem,
  viewedAt?: DateValue | null
): string {
  return `${item.name}|${item.updatedAt}|${viewedAt}|${item.deletedAt}|${JSON.stringify(item.appearance)}|${JSON.stringify(item.type === 'document' ? [item.viewerPermission, item.properties] : null)}`;
}

function getCrmCompanySearchText(company: CrmCompanyEntity): string {
  const domains = company.domains.map((d) => d.domain).join(' ');
  return domains ? `${company.name} | ${domains}` : company.name;
}

function getCrmCompanyVersion(
  company: CrmCompanyEntity,
  viewedAt?: string
): string {
  const domains = company.domains.map((d) => d.domain).join(',');
  return `${company.name}|${domains}|${company.updatedAt}|${viewedAt}|${company.iconUrl}|${company.customLogoFileId}`;
}

function getCrmContactVersion(contact: CrmContactEntity): string {
  return `${contact.name}|${contact.email}|${contact.hidden}|${contact.updatedAt}|${contact.lastInteraction}`;
}

function getSnippetVersion(snippet: SnippetEntity, viewedAt?: string): string {
  return `${snippet.name}|${snippet.updatedAt}|${viewedAt}|${JSON.stringify(snippet.appearance)}`;
}

function getSkillVersion(skill: SkillEntity, viewedAt?: string): string {
  return `${skill.name}|${skill.updatedAt}|${viewedAt}`;
}

/**
 * Merge two *already* sorted index arrays into a single sorted array.
 */
function mergeSortedIndices(a: IndexEntry[], b: IndexEntry[]): IndexEntry[] {
  const result: IndexEntry[] = [];
  let i = 0;
  let j = 0;

  while (i < a.length && j < b.length) {
    if (compareRecency(a[i], b[j]) <= 0) {
      result.push(a[i]);
      i++;
    } else {
      result.push(b[j]);
      j++;
    }
  }

  while (i < a.length) {
    result.push(a[i]);
    i++;
  }
  while (j < b.length) {
    result.push(b[j]);
    j++;
  }

  return result;
}

/**
 * Merge multiple *already* sorted index arrays into a single sorted array.
 */
function mergeMultipleSortedIndices(arrays: IndexEntry[][]): IndexEntry[] {
  if (arrays.length === 0) return [];
  if (arrays.length === 1) return arrays[0];
  return arrays.reduce((acc, arr) => mergeSortedIndices(acc, arr));
}

// Match the cache browse cursor's typename/id tie-break, including document
// subtypes that share one normalized record type. This keeps later pages from
// moving ahead of already loaded rows when their timestamps are equal.
const RECORD_TYPE_BY_BUCKET: Record<Bucket, string> = {
  channel: 'GraphqlSoupChannel',
  dm: 'GraphqlSoupChannel',
  chat: 'GraphqlSoupChat',
  crm_company: 'GraphqlSoupCrmCompany',
  crm_contact: 'GraphqlSoupCrmContact',
  document: 'GraphqlSoupDocument',
  task: 'GraphqlSoupDocument',
  snippet: 'GraphqlSoupDocument',
  skill: 'GraphqlSoupDocument',
  note: 'GraphqlSoupDocument',
  email: 'GraphqlSoupEmailThread',
  project: 'GraphqlSoupProject',
  person: 'GraphqlContact',
  agent_session: 'AgentSession',
  // Databases come from their REST list, not the Soup cache.
  database: 'Database',
  // Forms come from their REST list too.
  form: 'Form',
  // Routines come from the scheduled-action list.
  routine: 'Routine',
  initiative: 'GraphqlSoupInitiative',
};

function compareRecency(a: IndexEntry, b: IndexEntry): number {
  const timestampOrder = b.sortTimestamp - a.sortTimestamp;
  if (timestampOrder) return timestampOrder;
  const aType = RECORD_TYPE_BY_BUCKET[a.bucket];
  const bType = RECORD_TYPE_BY_BUCKET[b.bucket];
  if (aType !== bType) return aType < bType ? -1 : 1;
  return a.id === b.id ? 0 : a.id < b.id ? -1 : 1;
}

function sortIndexEntries(entries: IndexEntry[]): IndexEntry[] {
  entries.sort(compareRecency);
  return entries;
}

/** Builds Quick Access from history and its supporting entity sources. */
export function createQuickAccessValue(): QuickAccessContextValue {
  // History and the recent channel list follow cache changes closely only while
  // some list here reads the cache (an open menu, a typed search), and at most
  // once a minute otherwise: every cache change in a busy workspace would
  // reread them with nothing on screen, and a read as a list opens would
  // reorder the rows it has just shown.
  const [cacheReaders, setCacheReaders] = createSignal<Accessor<boolean>[]>([]);
  const listsReadCache = createMemo(() =>
    cacheReaders().some((reading) => reading())
  );

  // queries
  const historyQuery = useHistoryQueryWhileRead(listsReadCache);
  const directory = useChannelDirectory();
  const channelsLoading = () => !directory.complete();
  const directoryScope = useContactDirectoryScope();
  const rawDmActivityByUserId = useDmActivityByUserId();
  const dmActivityByUserId = createMemo(rawDmActivityByUserId, undefined, {
    equals: equalActivityMaps,
  });
  const {
    links: emailLinks,
    linkIds: emailLinkIds,
    isConnectedSecondaryInbox,
  } = useEmailLinksContext();
  // Cached email lists only threads in the viewer's inboxes (until the links
  // read answers, the ones the cache holds for them); the memo keeps its
  // identity while the links query refetches the same set.
  const emailViewer = createMemo(
    (): EmailViewer => ({
      userId: directoryScope().userId,
      linkIds: emailLinkIds()?.toSorted(),
    }),
    undefined,
    { equals: deepEqual }
  );
  // Read reactively: if the session abandons its cache mid-session, Quick
  // Access falls back to the directory's in-memory pages instead of the dead
  // host. The memo keeps the subscription below until the host itself changes.
  const cacheHost = createMemo(() => getGraphqlSoupCacheHost());
  const localDrafts = createLocalDraftSource(() => true);
  const draftItems = createMemo(() =>
    localDraftQuickAccessItems(localDrafts.drafts())
  );
  const [manualRefreshRevision, setManualRefreshRevision] = createSignal(0);
  const cachedChannelsQuery = useCachedGraphqlChannelsQuery(cacheHost);
  createEffect(() => {
    const host = cacheHost();
    if (!host) return;
    onCleanup(
      subscribeToVisibleCacheChanges(
        host,
        () => cachedChannelsQuery.refetch({ cancelRefetch: false }),
        {
          searchBuckets: () => ['channel', 'dm'],
          intervalMs: intervalWhileRead(
            listsReadCache,
            ACCOUNT_WIDE_REFRESH_INTERVAL_MS
          ),
        }
      )
    );
  });
  const { query: crmCompaniesQuery, companies: crmCompaniesAccessor } =
    useQuickAccessCrmCompaniesQuery();
  const { query: crmContactsQuery, contacts: crmContactsAccessor } =
    useQuickAccessCrmContactsQuery();
  const { query: snippetsQuery, snippets: snippetsAccessor } =
    useQuickAccessSnippetsQuery();
  const { query: skillsQuery, skills: skillsAccessor } =
    useQuickAccessSkillsQuery();

  const { query: agentSessionsQuery, sessions: agentSessionsAccessor } =
    useQuickAccessAgentSessionsQuery();
  const databasesQuery = useDatabasesQuery();
  const formsQuery = useFormsQuery();
  const schedulesQuery = useSchedulesQuery(() => true);
  const { query: initiativesQuery, initiatives: initiativesAccessor } =
    useQuickAccessInitiativesQuery();

  // stable cache for transformed items
  const itemCache = new Map<string, CacheEntry>();
  // Retire copied CRM rows even when no list observes the lazy index memos.
  createRenderEffect(
    on(crmAccessAllowed, (allowed) => {
      if (allowed) return;
      for (const [id, { item }] of itemCache) {
        if (item.bucket === 'crm_company' || item.bucket === 'crm_contact')
          itemCache.delete(id);
      }
    })
  );

  const recentlyViewedQuery = useRecentlyViewedSoupQuery();

  const soupViewedAtMap = createLazyMemo(() => {
    const map = new Map<string, string>();
    const data = queryReadyGate(recentlyViewedQuery)
      ? recentlyViewedQuery.data
      : undefined;
    if (!data) return map;
    for (const item of data) {
      if (item.viewedAt) map.set(item.id, item.viewedAt);
    }
    return map;
  });

  const historyEntries = createLazyMemo(() => {
    const viewedAtMap = soupViewedAtMap();
    const seenIds = new Set<string>();
    const allEntries: IndexEntry[] = [];

    // Process history items
    const historyData = queryReadyGate(historyQuery) ? historyQuery.data : [];
    for (const item of historyData) {
      if (item.deletedAt) continue;
      if (
        item.type === 'document' &&
        item.subType?.type === 'initiative_description'
      )
        continue;
      seenIds.add(item.id);

      const viewedAt = latestDate(viewedAtMap.get(item.id), item.viewedAt);

      const version = getHistoryItemVersion(item, viewedAt);
      const cached = itemCache.get(item.id);

      if (!cached || cached.version !== version) {
        const bucket = getBucketForHistoryItem(item);
        const entity = {
          ...historyItemToEntity(item),
          viewedAt,
        };
        const viewedAtMs = toTimestamp(viewedAt);
        const updatedAtMs = toTimestamp(item.updatedAt);
        const sortTimestamp = viewedAtMs || updatedAtMs;

        const quickAccessItem: QuickAccessItem = {
          kind: 'entity',
          id: item.id,
          bucket,
          searchText: getEntitySearchText(entity),
          sortTimestamp,
          timestamps: {
            viewedAt,
            updatedAt: item.updatedAt,
            createdAt: item.createdAt,
          },
          data: entity,
        };

        itemCache.set(item.id, { item: quickAccessItem, version });
        allEntries.push({ id: item.id, bucket, sortTimestamp });
      } else {
        allEntries.push({
          id: item.id,
          bucket: cached.item.bucket,
          sortTimestamp: cached.item.sortTimestamp,
        });
      }
    }

    return {
      entries: sortIndexEntries(allEntries),
      ids: seenIds,
    };
  });

  const channelEntries = createLazyMemo(() => {
    const startedAt = performance.now();
    const viewedAtMap = soupViewedAtMap();
    const allEntries: IndexEntry[] = [];
    const completeChannels = directory.channels();
    const cachedChannels =
      cacheHost() && queryReadyGate(cachedChannelsQuery)
        ? cachedChannelsQuery.data
        : [];

    // The recent cached list must not hide channels already in the directory.
    // Cached metadata wins for duplicates, retaining newer views, unless the
    // directory changed later: the cached list rereads only while a list here
    // reads the cache.
    const channelData = new Map(
      completeChannels.map((channel) => [
        channel.id,
        directoryQuickAccessChannel(channel),
      ])
    );
    for (const channel of cachedChannels) {
      const known = channelData.get(channel.id);
      if (
        known &&
        toTimestamp(known.updatedAt) > toTimestamp(channel.updatedAt)
      ) {
        channelData.set(channel.id, {
          ...known,
          viewedAt: latestDate(known.viewedAt, channel.viewedAt),
          interactedAt: latestDate(known.interactedAt, channel.interactedAt),
        });
        continue;
      }
      channelData.set(channel.id, {
        ...channel,
        viewedAt: latestDate(
          channelData.get(channel.id)?.viewedAt,
          channel.viewedAt
        ),
      });
    }
    for (const sourceChannel of channelData.values()) {
      const recentlyViewedAt = viewedAtMap.get(sourceChannel.id);
      const viewedAt = latestDate(recentlyViewedAt, sourceChannel.viewedAt);
      const cached = itemCache.get(sourceChannel.id);

      if (
        !cached?.channel ||
        !showsQuickAccessChannel(cached.channel, sourceChannel, viewedAt)
      ) {
        const channel = { ...sourceChannel, viewedAt };
        const quickAccessItem = channelToQuickAccessItem(channel);
        itemCache.set(channel.id, {
          item: quickAccessItem,
          channel,
        });
        allEntries.push({
          id: channel.id,
          bucket: quickAccessItem.bucket,
          sortTimestamp: quickAccessItem.sortTimestamp,
        });
      } else {
        allEntries.push({
          id: sourceChannel.id,
          bucket: cached.item.bucket,
          sortTimestamp: cached.item.sortTimestamp,
        });
      }
    }

    const entries = sortIndexEntries(allEntries);
    return {
      entries,
      completeCount: completeChannels.length,
      cachedCount: cachedChannels.length,
      buildDurationMs: performance.now() - startedAt,
    };
  });

  const crmCompanyEntries = createLazyMemo(() => {
    if (!crmAccessAllowed()) return [];
    const viewedAtMap = soupViewedAtMap();
    const allEntries: IndexEntry[] = [];

    // Process CRM companies (live soup list, complements the
    // recently-viewed feed which only has companies the user has
    // opened). Sort timestamp prefers viewed_at; falls back to
    // updated_at for unviewed companies — same shape as channels.
    const crmCompanyData = crmCompaniesAccessor();
    for (const company of crmCompanyData) {
      if (company.hidden) continue;
      const viewedAt =
        viewedAtMap.get(company.id) ?? company.viewedAt ?? undefined;

      const version = getCrmCompanyVersion(
        company,
        viewedAt as string | undefined
      );
      const cached = itemCache.get(company.id);

      if (!cached || cached.version !== version) {
        const entity: CrmCompanyEntity = {
          ...company,
          viewedAt: (viewedAt ?? company.viewedAt) as DateValue | null,
        };
        const viewedAtMs = toTimestamp(viewedAt);
        const updatedAtMs = toTimestamp(company.updatedAt);
        const sortTimestamp = viewedAtMs || updatedAtMs;

        const quickAccessItem: QuickAccessItem = {
          kind: 'entity',
          id: company.id,
          bucket: 'crm_company',
          searchText: getCrmCompanySearchText(entity),
          sortTimestamp,
          timestamps: {
            viewedAt,
            updatedAt: company.updatedAt,
            createdAt: company.createdAt,
          },
          data: entity,
        };

        itemCache.set(company.id, { item: quickAccessItem, version });
        allEntries.push({
          id: company.id,
          bucket: 'crm_company',
          sortTimestamp,
        });
      } else {
        allEntries.push({
          id: company.id,
          bucket: cached.item.bucket,
          sortTimestamp: cached.item.sortTimestamp,
        });
      }
    }

    return sortIndexEntries(allEntries);
  });

  // CRM contacts (live CRM list, most recently interacted first). They are
  // not Macro users, so they stay out of the 'person' bucket.
  const crmContactEntries = createLazyMemo(() => {
    if (!crmAccessAllowed()) return [];
    const allEntries: IndexEntry[] = [];
    for (const contact of crmContactsAccessor()) {
      if (contact.hidden) continue;
      const version = getCrmContactVersion(contact);
      const cached = itemCache.get(contact.id);
      const item =
        cached && cached.version === version
          ? cached.item
          : toCrmContactItem(contact);
      if (item !== cached?.item) itemCache.set(contact.id, { version, item });
      allEntries.push({
        id: contact.id,
        bucket: 'crm_contact',
        sortTimestamp: item.sortTimestamp,
      });
    }
    return sortIndexEntries(allEntries);
  });

  const snippetEntries = createLazyMemo(() => {
    const viewedAtMap = soupViewedAtMap();
    const seenIds = new Set(historyEntries().ids);
    const allEntries: IndexEntry[] = [];

    // Process snippets (live soup list, complements the history feed
    // which only has snippets the user has opened). Widens the pool to
    // team-shared snippets so the `;` menu lists snippets the user has
    // never opened. History-fed entries win for snippets the user has
    // already opened.
    const snippetData = snippetsAccessor();
    for (const snippet of snippetData) {
      if (seenIds.has(snippet.id)) continue;
      seenIds.add(snippet.id);

      const viewedAt =
        viewedAtMap.get(snippet.id) ?? snippet.viewedAt ?? undefined;

      const version = getSnippetVersion(
        snippet,
        viewedAt as string | undefined
      );
      const cached = itemCache.get(snippet.id);

      if (!cached || cached.version !== version) {
        const entity: SnippetEntity = {
          ...snippet,
          viewedAt: (viewedAt ?? snippet.viewedAt) as DateValue | null,
        };
        const viewedAtMs = toTimestamp(viewedAt);
        const updatedAtMs = toTimestamp(snippet.updatedAt);
        const sortTimestamp = viewedAtMs || updatedAtMs;

        const quickAccessItem: QuickAccessItem = {
          kind: 'entity',
          id: snippet.id,
          bucket: 'snippet',
          searchText: getEntitySearchText(entity),
          sortTimestamp,
          timestamps: {
            viewedAt,
            updatedAt: snippet.updatedAt,
            createdAt: snippet.createdAt,
          },
          data: entity,
        };

        itemCache.set(snippet.id, { item: quickAccessItem, version });
        allEntries.push({
          id: snippet.id,
          bucket: 'snippet',
          sortTimestamp,
        });
      } else {
        allEntries.push({
          id: snippet.id,
          bucket: cached.item.bucket,
          sortTimestamp: cached.item.sortTimestamp,
        });
      }
    }

    return sortIndexEntries(allEntries);
  });

  const skillEntries = createLazyMemo(() => {
    const viewedAtMap = soupViewedAtMap();
    const seenIds = new Set(historyEntries().ids);
    const allEntries: IndexEntry[] = [];

    // Process skills (live soup list, complements the history feed which
    // only has skills the user has opened). Widens the pool to shared
    // skills so the `/` menu lists skills the user has never opened.
    // History-fed entries win for skills the user has already opened.
    const skillData = skillsAccessor();
    for (const skill of skillData) {
      if (seenIds.has(skill.id)) continue;
      seenIds.add(skill.id);

      const viewedAt = viewedAtMap.get(skill.id) ?? skill.viewedAt ?? undefined;

      const version = getSkillVersion(skill, viewedAt as string | undefined);
      const cached = itemCache.get(skill.id);

      if (!cached || cached.version !== version) {
        const entity: SkillEntity = {
          ...skill,
          viewedAt: (viewedAt ?? skill.viewedAt) as DateValue | null,
        };
        const viewedAtMs = toTimestamp(viewedAt);
        const updatedAtMs = toTimestamp(skill.updatedAt);
        const sortTimestamp = viewedAtMs || updatedAtMs;

        const quickAccessItem: QuickAccessItem = {
          kind: 'entity',
          id: skill.id,
          bucket: 'skill',
          searchText: getEntitySearchText(entity),
          sortTimestamp,
          timestamps: {
            viewedAt,
            updatedAt: skill.updatedAt,
            createdAt: skill.createdAt,
          },
          data: entity,
        };

        itemCache.set(skill.id, { item: quickAccessItem, version });
        allEntries.push({
          id: skill.id,
          bucket: 'skill',
          sortTimestamp,
        });
      } else {
        allEntries.push({
          id: skill.id,
          bucket: cached.item.bucket,
          sortTimestamp: cached.item.sortTimestamp,
        });
      }
    }

    return sortIndexEntries(allEntries);
  });

  const agentSessionEntries = createLazyMemo(() => {
    const viewedAtMap = soupViewedAtMap();
    const entries: IndexEntry[] = [];
    for (const session of agentSessionsAccessor()) {
      const viewedAt = viewedAtMap.get(session.id) ?? session.viewedAt;
      const sortTimestamp =
        toTimestamp(viewedAt) || toTimestamp(session.updatedAt);
      const entity = { ...session, viewedAt };
      const version = JSON.stringify(entity);
      const cached = itemCache.get(session.id);
      if (!cached || cached.version !== version) {
        itemCache.set(session.id, {
          version,
          item: {
            kind: 'entity',
            id: session.id,
            bucket: 'agent_session',
            searchText: `${session.name} ${session.bot?.name ?? ''}`,
            sortTimestamp,
            timestamps: {
              viewedAt,
              updatedAt: session.updatedAt,
              createdAt: session.createdAt,
            },
            data: entity,
          },
        });
      }
      entries.push({ id: session.id, bucket: 'agent_session', sortTimestamp });
    }
    return sortIndexEntries(entries);
  });

  // Databases are not Soup entities and have no view history, so creation
  // time is the only timestamp to sort on.
  const databaseEntries = createLazyMemo(() => {
    const entries: IndexEntry[] = [];
    const listed = databasesQuery.isSuccess ? databasesQuery.data : [];
    for (const { database, grant } of listed) {
      if (database.trashed_at) continue;
      const sortTimestamp = toTimestamp(database.created_at);
      const entity: DatabaseEntity = {
        type: 'database',
        id: database.id,
        name: database.name,
        appearance: readEntityAppearance(database.appearance),
        ownerId: database.owner_id,
        createdAt: database.created_at,
        grant,
      };
      const version = JSON.stringify(entity);
      const cached = itemCache.get(database.id);
      if (!cached || cached.version !== version) {
        itemCache.set(database.id, {
          version,
          item: {
            kind: 'entity',
            id: database.id,
            bucket: 'database',
            searchText: database.name,
            sortTimestamp,
            timestamps: { createdAt: database.created_at },
            data: entity,
          },
        });
      }
      entries.push({ id: database.id, bucket: 'database', sortTimestamp });
    }
    return sortIndexEntries(entries);
  });

  // Forms, like databases, have only a creation time to sort on.
  const formEntries = createLazyMemo(() => {
    const entries: IndexEntry[] = [];
    const listed = formsQuery.isSuccess ? formsQuery.data : [];
    for (const { form, access } of listed) {
      const sortTimestamp = toTimestamp(form.createdAt);
      const entity: FormEntity = {
        type: 'form',
        id: form.id,
        name: form.name,
        appearance: readEntityAppearance(form.appearance),
        ownerId: form.ownerId,
        createdAt: form.createdAt,
        access,
      };
      const version = JSON.stringify(entity);
      const cached = itemCache.get(form.id);
      if (!cached || cached.version !== version) {
        itemCache.set(form.id, {
          version,
          item: {
            kind: 'entity',
            id: form.id,
            bucket: 'form',
            searchText: form.name,
            sortTimestamp,
            timestamps: { createdAt: form.createdAt },
            data: entity,
          },
        });
      }
      entries.push({ id: form.id, bucket: 'form', sortTimestamp });
    }
    return sortIndexEntries(entries);
  });

  // Routines have no view history; their last change is the closest signal.
  const routineEntries = createLazyMemo(() => {
    const entries: IndexEntry[] = [];
    const schedules = schedulesQuery.isSuccess ? schedulesQuery.data : [];
    for (const schedule of schedules) {
      const routine = scheduleToEntity(schedule);
      if (!routine) continue;
      const sortTimestamp =
        toTimestamp(routine.updatedAt) || toTimestamp(routine.createdAt);
      const version = JSON.stringify(routine);
      const cached = itemCache.get(routine.id);
      if (!cached || cached.version !== version) {
        itemCache.set(routine.id, {
          version,
          item: {
            kind: 'entity',
            id: routine.id,
            bucket: 'routine',
            searchText: routine.name,
            sortTimestamp,
            timestamps: {
              updatedAt: routine.updatedAt,
              createdAt: routine.createdAt,
            },
            data: routine,
          },
        });
      }
      entries.push({ id: routine.id, bucket: 'routine', sortTimestamp });
    }
    return sortIndexEntries(entries);
  });

  const initiativeEntries = createLazyMemo(() => {
    const viewedAtMap = soupViewedAtMap();
    const entries: IndexEntry[] = [];
    for (const initiative of initiativesAccessor()) {
      const viewedAt = viewedAtMap.get(initiative.id) ?? initiative.viewedAt;
      const item = initiativeToQuickAccessItem(initiative, viewedAt);
      const version = JSON.stringify(item.data);
      const cached = itemCache.get(initiative.id);
      if (!cached || cached.version !== version) {
        itemCache.set(initiative.id, { version, item });
      }
      entries.push({
        id: initiative.id,
        bucket: 'initiative',
        sortTimestamp: item.sortTimestamp,
      });
    }
    return sortIndexEntries(entries);
  });

  const processedData = createLazyMemo(() => {
    const allEntries = mergeMultipleSortedIndices([
      historyEntries().entries,
      channelEntries().entries,
      crmCompanyEntries(),
      crmContactEntries(),
      snippetEntries(),
      skillEntries(),
      agentSessionEntries(),
      databaseEntries(),
      formEntries(),
      routineEntries(),
      initiativeEntries(),
    ]);
    const seenIds = new Set(allEntries.map((entry) => entry.id));

    // Clean up stale cache entries (items that no longer exist)
    for (const id of itemCache.keys()) {
      if (!seenIds.has(id)) {
        itemCache.delete(id);
      }
    }

    // Deduplicate by id - keep the first occurrence (most recent timestamp)
    const deduplicatedEntries: IndexEntry[] = [];
    const dedupeSet = new Set<string>();
    for (const entry of allEntries) {
      if (!dedupeSet.has(entry.id)) {
        dedupeSet.add(entry.id);
        deduplicatedEntries.push(entry);
      }
    }

    return deduplicatedEntries;
  });

  const getById = (id: string): QuickAccessItem | undefined => {
    const item =
      draftItems().find((item) => item.id === id) ?? itemCache.get(id)?.item;
    if (
      !crmAccessAllowed() &&
      (item?.bucket === 'crm_company' || item?.bucket === 'crm_contact')
    )
      return undefined;
    return item;
  };

  const resolveEntries = (entries: IndexEntry[]): QuickAccessItem[] => {
    const result: QuickAccessItem[] = [];
    for (const entry of entries) {
      const cached = itemCache.get(entry.id);
      if (cached) {
        result.push(cached.item);
      }
    }
    return result;
  };

  // Pre-compute individual bucket index lists (each already sorted)
  const bucketIndices = createLazyMemo<Map<Bucket, IndexEntry[]>>(() => {
    const map = new Map<Bucket, IndexEntry[]>();
    for (const entry of processedData()) {
      const list = map.get(entry.bucket);
      if (list) {
        list.push(entry);
      } else {
        map.set(entry.bucket, [entry]);
      }
    }
    return map;
  });

  const preBakedIndices = createLazyMemo<
    Record<BucketCombination, IndexEntry[]>
  >(() => {
    const indices = bucketIndices();
    return {
      all: processedData(),
      channels: mergeMultipleSortedIndices([
        indices.get('dm') ?? [],
        indices.get('channel') ?? [],
      ]),
      documents: mergeMultipleSortedIndices([
        indices.get('document') ?? [],
        indices.get('note') ?? [],
        indices.get('task') ?? [],
        indices.get('snippet') ?? [],
        indices.get('skill') ?? [],
        indices.get('chat') ?? [],
        indices.get('project') ?? [],
        indices.get('database') ?? [],
        indices.get('form') ?? [],
        indices.get('initiative') ?? [],
      ]),
    };
  });

  // helper to get a pre-baked index list if the bucket combination matches
  const getPreBakedIndices = (buckets: Bucket[]): IndexEntry[] | undefined => {
    const baked = preBakedIndices();
    const bucketSet = new Set(buckets);

    for (const [name, combo] of Object.entries(BUCKET_COMBINATIONS)) {
      if (
        combo.length === buckets.length &&
        combo.every((b) => bucketSet.has(b))
      ) {
        return baked[name as BucketCombination];
      }
    }
    return undefined;
  };

  // API: useList
  // Optimized for common cases:
  // 1. No buckets = return pre-sorted all items list
  // 2. Single bucket = return pre-computed bucket list
  // 3. Pre-baked combination = return pre-merged list
  // 4. Other combinations = merge-sort bucket lists
  //
  // Items are resolved lazily
  const useList = ((
    ...args: Bucket[] | [QuickAccessListOptions]
  ): QuickAccessList => {
    const first = args[0];
    const options = typeof first === 'object' ? first : undefined;
    const buckets = options ? [...options.buckets] : (args as Bucket[]);
    const projectedBuckets = createMemo(() =>
      (buckets.length ? buckets : BUCKET_COMBINATIONS.all).filter(
        (bucket) =>
          (bucket !== 'crm_company' && bucket !== 'crm_contact') ||
          crmAccessAllowed()
      )
    );
    const personExclusions = createContactExclusions(
      function* () {
        yield* options?.excludedPeople?.() ?? [];
        for (const link of emailLinks()) {
          if (!link.is_primary)
            yield `macro|${link.email_address.toLowerCase()}`;
        }
      },
      () => (options?.excludeSelf ? directoryScope().userId : undefined)
    );
    const listsPeople = () =>
      projectedBuckets().includes('person') && options?.enabled?.() !== false;
    const personList = createPersonList({
      scope: directoryScope,
      resetKey: personExclusions.key,
      localBudgetMs: options?.peopleLocalBudgetMs,
      search: () => options?.searchTerm?.() ?? '',
      enabled: listsPeople,
      teammates: useTeammateIds(listsPeople),
      policy: () => {
        const viewer = directoryScope().userId;
        return {
          mode: options?.peopleMode ?? 'command',
          senderDomain:
            options?.peopleMode === 'property' ||
            options?.peopleMode === 'recipient'
              ? viewer?.split('@')[1]
              : undefined,
          excluded: personExclusions.native(),
          listPriority: options?.peopleListPriority?.(),
        };
      },
      activity: dmActivityByUserId,
      excluded: (id) =>
        personExclusions.ids().has(id) || isConnectedSecondaryInbox(id),
      conversation: (id) => {
        channelEntries();
        const item = itemCache.get(id)?.item;
        return item?.kind === 'entity' && item.data.type === 'channel'
          ? { ...item, data: item.data }
          : undefined;
      },
    });
    const baseList = createLazyMemo(() => {
      const activeBuckets = projectedBuckets();
      if (
        options?.enabled?.() === false ||
        activeBuckets.length === 0 ||
        activeBuckets.every((bucket) => bucket === 'person')
      )
        return [];
      let indices: IndexEntry[];

      if (activeBuckets.length === 1) {
        // Single bucket = return pre-computed bucket list
        indices = bucketIndices().get(activeBuckets[0]) ?? [];
      } else {
        // Check for pre-baked combination
        const preBaked = getPreBakedIndices(activeBuckets);
        if (preBaked) {
          indices = preBaked;
        } else {
          // Fallback: merge-sort the requested bucket index lists
          const allIndices = bucketIndices();
          const indicesToMerge = activeBuckets
            .map((b) => allIndices.get(b) ?? [])
            .filter((arr) => arr.length > 0);
          indices = mergeMultipleSortedIndices(indicesToMerge);
        }
      }

      return [
        ...(activeBuckets.includes('email') ? draftItems() : []),
        ...resolveEntries(indices),
      ];
    });

    const localItems = createLazyMemo(() =>
      options
        ? searchQuickAccessItems(
            baseList(),
            options.searchTerm?.() ?? '',
            directoryScope().userId
          )
        : baseList()
    );
    // A retired host degrades this list to local items; later lists skip it.
    const projectionHost = options ? cacheHost() : undefined;
    const readsCache = () =>
      options?.enabled?.() !== false && options?.readsCache?.() !== false;
    if (projectionHost) {
      const reading = () => cacheHost() === projectionHost && readsCache();
      setCacheReaders((readers) => [...readers, reading]);
      onCleanup(() =>
        setCacheReaders((readers) =>
          readers.filter((entry) => entry !== reading)
        )
      );
    }
    const [cacheRevision, setCacheRevision] = createSignal(0);
    // Until the links read answers, one read of the cache's record of the
    // viewer's inboxes serves every query of a revision.
    const viewerInboxes: ReadViewerInboxes = projectionHost
      ? createViewerInboxes(projectionHost)
      : () => [];
    createEffect(() => {
      if (!projectionHost || cacheHost() !== projectionHost) return;
      // A list that stops reading the cache searches afresh when it starts
      // again, so it has no use for change notifications meanwhile; in a busy
      // workspace they arrive constantly.
      if (!readsCache()) return;
      onCleanup(
        subscribeToVisibleCacheChanges(
          projectionHost,
          () => {
            setCacheRevision((revision) => revision + 1);
          },
          {
            searchBuckets: () =>
              projectedBuckets().filter((bucket) => bucket !== 'person'),
            intervalMs: ACCOUNT_WIDE_REFRESH_INTERVAL_MS,
          }
        )
      );
    });
    const projected =
      options && projectionHost
        ? createProjectedList<QuickAccessItem>({
            host: projectionHost,
            get buckets() {
              return projectedBuckets();
            },
            revision: () => {
              // Inboxes loading or changing decide which cached threads list.
              if (projectedBuckets().includes('email')) emailViewer();
              return cacheRevision() + manualRefreshRevision();
            },
            searchTerm: options.searchTerm,
            // An empty bucket list means "all" to the cache, not "none".
            enabled: () => projectedBuckets().length > 0 && readsCache(),
            existingItems: localItems,
            filterPreviousItems: (items, query) =>
              filterQuickAccessItems(items, query, directoryScope().userId),
            sourceAttributes: () => {
              const channelIndex = channelEntries();
              return {
                'search.channel_index.complete_count':
                  channelIndex.completeCount,
                'search.channel_index.cached_recent_count':
                  channelIndex.cachedCount,
                'search.channel_index.merged_count':
                  channelIndex.entries.length,
                'search.channel_index.last_build_ms':
                  channelIndex.buildDurationMs,
              };
            },
            materialize: async (documents, query, signal) => {
              const rowHost = searchRowHost(projectionHost, query);
              const idOf = (recordKey: string) =>
                recordKey.slice(recordKey.indexOf(':') + 1);
              const refreshPermissions =
                options.documentPermissions?.() === true;
              const missing = historyRowsToMaterialize(
                documents,
                (id) => itemCache.has(id),
                refreshPermissions
              );
              // Like its rows, a typed search's inbox and share reads run
              // with it; a browse's wait behind queued writes.
              const rank: Pick<EntityFilterOptions, 'priority'> = query
                ? { priority: 'typed-search' }
                : {};
              const [
                historyItems,
                cachedChannelItems,
                cachedCompanies,
                cachedContacts,
                cachedEmails,
                cachedInitiatives,
              ] = await Promise.all([
                materializeCachedGraphqlHistoryItems(
                  rowHost,
                  missing,
                  refreshPermissions,
                  refreshPermissions
                ),
                materializeCachedGraphqlChannels(rowHost, documents),
                materializeCachedGraphqlCrmCompanies(rowHost, missing, signal),
                materializeCachedGraphqlCrmContacts(rowHost, missing),
                materializeCachedEmailItems(
                  {
                    readRecordsByKeys: (args) =>
                      rowHost.readRecordsByKeys(args),
                    entityFilter: (args, options) =>
                      projectionHost.entityFilter(args, options),
                  },
                  documents,
                  // Its own read, which the other buckets never wait on.
                  viewerInboxes(
                    emailViewer(),
                    cacheRevision() + manualRefreshRevision(),
                    rank
                  ),
                  { signal, ...rank }
                ),
                materializeCachedGraphqlInitiatives(rowHost, documents),
              ]);
              const historyById = new Map(
                historyItems.map((item) => [item.id, item])
              );
              const channelsById = new Map(
                cachedChannelItems.map((item) => [item.id, item])
              );
              const contactsById = new Map(
                cachedContacts.map((contact) => [contact.id, contact])
              );
              const initiativesById = new Map(
                cachedInitiatives.map((initiative) => [
                  initiative.id,
                  initiative,
                ])
              );
              const rowOf = (
                document: SearchDocumentWire,
                emailsById: ReadonlyMap<string, QuickAccessItem>,
                companiesById: ReadonlyMap<string, CrmCompanyEntity>
              ): QuickAccessItem[] => {
                const id = idOf(document.recordKey);
                if (document.bucket === 'email') {
                  const email = emailsById.get(id);
                  return email ? [email] : [];
                }
                const channel = channelsById.get(id);
                if (channel) {
                  return [
                    channelToQuickAccessItem({
                      ...channel,
                      viewedAt: latestDate(
                        soupViewedAtMap().get(id),
                        channel.viewedAt
                      ),
                    }),
                  ];
                }
                const initiative = initiativesById.get(id);
                if (initiative) {
                  return [
                    initiativeToQuickAccessItem(
                      initiative,
                      soupViewedAtMap().get(id)
                    ),
                  ];
                }
                const cached = itemCache.get(id)?.item;
                const historyItem = historyById.get(id);
                if (cached)
                  return [
                    withRefreshedDocumentPermission(
                      cached,
                      historyItem,
                      document.recordKey,
                      refreshPermissions
                    ),
                  ];
                if (historyItem) {
                  const viewedAt = latestDate(
                    soupViewedAtMap().get(id),
                    historyItem.viewedAt
                  );
                  const entity = {
                    ...historyItemToEntity(historyItem),
                    viewedAt,
                  };
                  return [
                    {
                      kind: 'entity',
                      id,
                      bucket: getBucketForHistoryItem(historyItem),
                      searchText: getEntitySearchText(entity),
                      sortTimestamp:
                        toTimestamp(viewedAt) ||
                        toTimestamp(historyItem.updatedAt),
                      timestamps: {
                        viewedAt,
                        updatedAt: historyItem.updatedAt,
                        createdAt: historyItem.createdAt,
                      },
                      data: entity,
                    },
                  ];
                }
                const contact = contactsById.get(id);
                if (contact) return [toCrmContactItem(contact)];
                const company = companiesById.get(id);
                if (company) {
                  return [
                    {
                      kind: 'entity',
                      id,
                      bucket: 'crm_company',
                      searchText: getCrmCompanySearchText(company),
                      sortTimestamp:
                        toTimestamp(company.viewedAt) ||
                        toTimestamp(company.updatedAt),
                      timestamps: {
                        viewedAt: company.viewedAt,
                        updatedAt: company.updatedAt,
                        createdAt: company.createdAt,
                      },
                      data: company,
                    },
                  ];
                }
                return [];
              };
              const rowsFor = (
                emails: readonly QuickAccessItem[],
                companies: readonly CrmCompanyEntity[] = cachedCompanies.items
              ): QuickAccessItem[] => {
                const emailsById = new Map(
                  emails.map((item) => [item.id, item])
                );
                const companiesById = new Map(
                  companies.map((company) => [company.id, company])
                );
                return documents.flatMap((document) =>
                  rowOf(document, emailsById, companiesById)
                );
              };
              // Cached rows publish immediately; slower company hydration and
              // shared-mail reads join through the same deferred page contract.
              const { items: ownEmails, withShared, pendingIds } = cachedEmails;
              if (!withShared && !cachedCompanies.complete)
                return rowsFor(ownEmails);
              const finish = async () => {
                const [emails, companies] = await Promise.all([
                  withShared?.catch(() => ownEmails) ?? ownEmails,
                  cachedCompanies.complete ?? cachedCompanies.items,
                ]);
                return rowsFor(emails, companies);
              };
              return {
                rows: rowsFor(ownEmails),
                complete: finish(),
                pendingIds: [
                  ...(pendingIds ?? []),
                  ...(cachedCompanies.pendingIds ?? []),
                ],
              };
            },
          })
        : undefined;

    const buildList = (): QuickAccessItem[] => {
      const local = [...localItems(), ...personList.items()];
      if (!projected || options?.enabled?.() === false)
        return deduplicateContactItems(local);

      // Search describes cached contents, not corpus completeness. Merge known
      // rows before sorting recency so hydration cannot promote older items.
      const matched = new Set(local);
      const localDraftIds = new Set(
        draftItems()
          .filter((item) => matched.has(item))
          .map((item) => item.id)
      );
      const ranked = projected
        .items()
        .filter((item) => !localDraftIds.has(item.id))
        .map((item) => {
          const cached = itemCache.get(item.id)?.item;
          if (!cached) return item;
          const documentWithPermission = documentWithProjectedPermission(
            item,
            cached
          );
          if (documentWithPermission) return documentWithPermission;
          // Projected channels and projects carry current cache metadata even
          // when their REST list still has an older name. Only overlay newer
          // views.
          if (
            item.kind === 'entity' &&
            (item.data.type === 'channel' || item.data.type === 'initiative')
          ) {
            const viewedAt = latestDate(
              item.timestamps.viewedAt,
              cached.timestamps.viewedAt
            );
            return {
              ...item,
              sortTimestamp:
                toTimestamp(viewedAt) || toTimestamp(item.timestamps.updatedAt),
              timestamps: { ...item.timestamps, viewedAt },
              data: { ...item.data, viewedAt },
            };
          }
          return cached;
        });
      const seen = new Set(ranked.map((item) => item.id));
      const combined = ranked.concat(
        local.filter((item) => !seen.has(item.id))
      );
      return preservePersonOrder(
        deduplicateContactItems(
          options?.searchTerm?.().trim()
            ? combined
            : combined.sort(compareRecency)
        ),
        combined
      );
    };
    const list = createLazyMemo<QuickAccessItem[]>(
      (listed) => keepUnchangedRows(listed, buildList()),
      []
    );
    return {
      items: list,
      windowKey: personList.windowKey,
      totalCount: () => list().length,
      hasMore: () => personList.hasMore() || (projected?.hasMore() ?? false),
      isLoading: () =>
        options?.enabled?.() !== false &&
        Boolean(
          personList.isLoading() ||
            projected?.isLoading() ||
            historyQuery.isLoading ||
            (cacheHost() ? cachedChannelsQuery.isLoading : channelsLoading())
        ),
      isSearching: () =>
        options?.enabled?.() !== false && (projected?.isSearching() ?? false),
      isLoadingMore: () =>
        personList.isLoadingMore() || (projected?.isLoadingMore() ?? false),
      error: () => personList.error() ?? projected?.error(),
      loadMore: async () => {
        await Promise.all([personList.loadMore(), projected?.loadMore()]);
      },
      // Each failed source reads its page again; the projected list retries
      // through its ordinary pagination.
      retry: async () => {
        await Promise.all([
          personList.error() ? personList.retry?.() : undefined,
          projected?.error() ? projected.loadMore() : undefined,
        ]);
      },
    };
  }) as QuickAccessContextValue['useList'];

  // CRM companies are additive — they fold into the list when their query
  // resolves rather than gating quick access on a slower/failing CRM fetch.
  const isLoading = () =>
    historyQuery.isLoading ||
    (cacheHost() ? cachedChannelsQuery.isLoading : channelsLoading());

  const refresh = () => {
    if (cacheHost()) {
      setManualRefreshRevision((revision) => revision + 1);
      fireAndForget(cachedChannelsQuery.refetch(), 'quick-access');
    }
    fireAndForget(historyQuery.refetch(), 'quick-access');
    fireAndForget(crmCompaniesQuery.refetch(), 'quick-access');
    fireAndForget(crmContactsQuery.refetch(), 'quick-access');
    fireAndForget(snippetsQuery.refetch(), 'quick-access');
    fireAndForget(skillsQuery.refetch(), 'quick-access');
    fireAndForget(agentSessionsQuery.refetch(), 'quick-access');
    fireAndForget(databasesQuery.refetch(), 'quick-access');
    fireAndForget(formsQuery.refetch(), 'quick-access');
    fireAndForget(schedulesQuery.refetch(), 'quick-access');
    fireAndForget(initiativesQuery.refetch(), 'quick-access');
  };

  return {
    useList,
    usesRecordSelection: () => false,
    usesSearchProjection: () => cacheHost() !== undefined,
    isLoading,
    refresh,
    getById,
    interactionForUser: (id) => dmActivityByUserId().get(id),
  };
}
