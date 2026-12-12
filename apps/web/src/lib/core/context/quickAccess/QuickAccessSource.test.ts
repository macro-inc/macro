import type { LocalDraft } from '@app/features/email-compose/core/local-draft';
import {
  SearchProvider,
  type SoupSearchPoolEntry,
  useSearchContext,
} from '@app/features/soup/search/context';
import type {
  CrmCompanyEntity,
  CrmContactEntity,
  InitiativeEntity,
} from '@entity';
import type {
  CacheChangeListener,
  CacheChangeOptions,
  CacheHost,
} from '@graphql-cache/host/types';
import type {
  ReadRecordsByKeysArgs,
  ReadRecordsByKeysResult,
  SearchCacheArgs,
  SearchCachePage,
  SearchDocumentWire,
} from '@graphql-cache/index';
import { INITIAL_CACHE_REVISION } from '@graphql-cache/index';
import type { HydrationSearchChanges } from '@graphql-cache/protocol';
import { Telemetry } from '@macro-inc/observability';
import { trace } from '@opentelemetry/api';
import {
  BasicTracerProvider,
  InMemorySpanExporter,
  SimpleSpanProcessor,
} from '@opentelemetry/sdk-trace-base';
import {
  PROPERTY_OPTION_IDS,
  SYSTEM_PROPERTY_IDS,
} from '@property/identifiers';
import type { DirectoryChannel } from '@queries/channel/directory-core';
import type { CachedGraphqlChannel } from '@queries/channel/graphql';
import { directoryChannel } from '@queries/channel/tests/directory-channel';
import type { HistoryItem } from '@queries/history/types';
import type { Link } from '@service-email/generated/schemas';
import type { ScheduledAction } from '@service-scheduled-action/generated/schemas';
import type { ListedDatabase } from '@service-storage/generated/schemas/listedDatabase';
import type { SoupProperty } from '@service-storage/generated/schemas/soupProperty';
import { render } from '@solidjs/testing-library';
import {
  QueryClient,
  QueryClientProvider,
  type UseQueryResult,
  useQuery,
} from '@tanstack/solid-query';
import {
  type Accessor,
  createComponent,
  createMemo,
  createRenderEffect,
  createRoot,
  createSignal,
  getOwner,
  type Owner,
  runWithOwner,
} from 'solid-js';
import {
  afterEach,
  beforeAll,
  beforeEach,
  describe,
  expect,
  it,
  vi,
} from 'vitest';
import { useQuickAccess } from './context';
import type { createPersonList } from './person-list';
import { MAX_BROWSE_PAGES_PER_LOAD } from './projected-list';
import { QuickAccessProvider } from './QuickAccessProvider';
import { createQuickAccessValue } from './QuickAccessSource';
import {
  BUCKET_COMBINATIONS,
  type QuickAccessContextValue,
  type QuickAccessListOptions,
} from './types';

vi.mock(
  '@property',
  () => import('@app/features/property/editors/selectors/entityUtils')
);
const localDrafts = vi.hoisted(() => ({ read: (): LocalDraft[] => [] }));
vi.mock('@queries/email/local-draft-source', async () => ({
  createLocalDraftSource: (enabled: () => boolean) => ({
    drafts: () => (enabled() ? localDrafts.read() : []),
    ready: () => true,
  }),
}));

const mocks = vi.hoisted(() => ({
  personPolicies: [] as Parameters<typeof createPersonList>[0]['policy'][],
  search: vi.fn<(args: SearchCacheArgs) => Promise<SearchCachePage>>(),
  history: [] as HistoryItem[],
  projectedPermission: undefined as 'EDIT' | 'VIEW' | undefined,
  projectedProperties: undefined as SoupProperty[] | undefined,
  channels: vi.fn<() => DirectoryChannel[]>(() => []),
  cachedChannels: (): CachedGraphqlChannel[] => [],
  projectedChannels: [] as CachedGraphqlChannel[],
  changed: undefined as
    | ((changes?: HydrationSearchChanges) => void)
    | undefined,
  unsubscribe: vi.fn(),
  channelRefetch: vi.fn(),
  onCacheChanged: vi.fn(),
  readRecordsByKeys: vi.fn<CacheHost['readRecordsByKeys']>(),
  entityFilter: vi.fn<CacheHost['entityFilter']>(),
  readQuery: vi.fn<CacheHost['readQuery']>(),
  companies: [] as CrmCompanyEntity[],
  crmContacts: [] as CrmContactEntity[],
  initiatives: [] as InitiativeEntity[],
  databases: [] as ListedDatabase[],
  schedules: [] as ScheduledAction[],
  // `undefined` while the links read has not answered.
  emailLinks: ():
    | Pick<Link, 'id' | 'email_address' | 'is_primary'>[]
    | undefined => [],
  crmAllowed: (): boolean => true,
  cacheEnabled: true,
  historyReading: undefined as (() => boolean) | undefined,
  queries: {} as Partial<
    Record<
      'history' | 'channels' | 'recently-viewed',
      () => UseQueryResult<unknown[]>
    >
  >,
}));
vi.mock('@service-storage/crm-access-authority', () => ({
  crmAccessAllowed: () => mocks.crmAllowed(),
}));
vi.mock('@core/context/user', () => ({
  useIsAuthenticated: () => () => true,
  useUserId: () => () => 'viewer',
}));

vi.mock('@core/constant/allBlocks', () => ({
  itemToSafeName: (item: { name: string }) => item.name,
}));
vi.mock('@core/context/channels', async () => {
  const { staticChannelDirectory } = await import('@queries/channel/directory');
  return {
    useChannelDirectory: () => staticChannelDirectory(() => mocks.channels()),
    useDmActivityByUserId: () => () => new Map(),
  };
});
vi.mock('@queries/contacts/use-directory', () => ({
  useContactDirectoryScope: () => () => ({ userId: 'viewer' }),
}));
vi.mock('@queries/team/roster', () => ({
  useTeammateIds: () => () => new Set<string>(),
}));
vi.mock('./person-list', () => ({
  createPersonList: (options: Parameters<typeof createPersonList>[0]) => {
    mocks.personPolicies.push(options.policy);
    return {
      items: () => [],
      totalCount: () => 0,
      hasMore: () => false,
      isLoading: () => false,
      isLoadingMore: () => false,
      error: () => undefined,
      loadMore: async () => {},
    };
  },
}));
vi.mock('@core/context/emailLinks', () => ({
  useEmailLinksContext: () => ({
    links: () => mocks.emailLinks() ?? [],
    linkIds: () => mocks.emailLinks()?.map((link) => link.id),
    isConnectedSecondaryInbox: () => false,
  }),
}));
vi.mock('@core/user', () => ({
  useIsConnectedSecondaryInbox: () => () => false,
}));
vi.mock('@queries/channel/channels', () => ({
  useCachedGraphqlChannelsQuery: () =>
    mocks.queries.channels?.() ?? {
      get data() {
        return mocks.cachedChannels();
      },
      isSuccess: true,
      isLoading: false,
      refetch: mocks.channelRefetch,
    },
}));
vi.mock('@queries/channel/graphql', () => ({
  materializeCachedGraphqlChannels: async (
    _host: unknown,
    documents: SearchDocumentWire[]
  ) =>
    mocks.projectedChannels.filter((channel) =>
      documents.some(
        (document) => document.recordKey === `GraphqlSoupChannel:${channel.id}`
      )
    ),
}));
vi.mock('@queries/history/history', () => ({
  useHistoryQueryWhileRead: (reading: () => boolean) => {
    mocks.historyReading = reading;
    return (
      mocks.queries.history?.() ?? {
        data: mocks.history,
        isSuccess: true,
        isLoading: false,
        refetch: vi.fn(),
      }
    );
  },
}));
vi.mock('@queries/history/graphql', () => ({
  materializeCachedGraphqlHistoryItems: async (
    _host: unknown,
    documents: SearchDocumentWire[]
  ): Promise<HistoryItem[]> =>
    documents
      .filter(
        (document) => document.bucket === 'note' || document.bucket === 'task'
      )
      .map((document) => ({
        id: document.recordKey.split(':')[1],
        type: 'document',
        fileType: 'md',
        subType:
          document.bucket === 'task'
            ? { type: 'task', is_completed: false }
            : null,
        viewerPermission: mocks.projectedPermission
          ? {
              __typename: 'GraphqlAccessLevelPermission',
              accessLevel: mocks.projectedPermission,
            }
          : null,
        properties: mocks.projectedProperties,
        name: document.searchText,
        ownerId: 'owner',
      })),
}));
vi.mock('@queries/soup/quick-access-agent-sessions', () => ({
  useQuickAccessAgentSessionsQuery: () => ({ query: {}, sessions: () => [] }),
}));
vi.mock('@queries/soup/quick-access-initiatives', () => ({
  useQuickAccessInitiativesQuery: () => ({
    query: { refetch: vi.fn() },
    initiatives: () => mocks.initiatives,
  }),
}));
vi.mock('@app/features/crm/crm-search', async () => ({
  ...(await import('@app/features/crm/queries/graphql')),
  useQuickAccessCrmCompaniesQuery: () => ({
    query: {},
    companies: () => mocks.companies,
  }),
  useQuickAccessCrmContactsQuery: () => ({
    query: { refetch: vi.fn() },
    contacts: () => mocks.crmContacts,
  }),
}));
vi.mock('@app/features/crm/record-adapter', async () => ({
  ...(await import('@app/features/crm/queries/graphql')),
}));
vi.mock('@queries/soup/quick-access-skills', () => ({
  useQuickAccessSkillsQuery: () => ({ query: {}, skills: () => [] }),
}));
vi.mock('@queries/soup/quick-access-snippets', () => ({
  useQuickAccessSnippetsQuery: () => ({ query: {}, snippets: () => [] }),
}));
vi.mock('@queries/soup/recently-viewed', () => ({
  useRecentlyViewedSoupQuery: () =>
    mocks.queries['recently-viewed']?.() ?? { data: [], isSuccess: true },
}));
vi.mock('@queries/storage/databases', () => ({
  useDatabasesQuery: () => ({ data: mocks.databases, isSuccess: true }),
}));
vi.mock('@queries/storage/forms', () => ({
  useFormsQuery: () => ({ data: [], isSuccess: true }),
}));
vi.mock('@app/features/routines/queries/schedules', () => ({
  useSchedulesQuery: () => ({ data: mocks.schedules, isSuccess: true }),
}));
vi.mock('@service-storage/util/filename', () => ({
  formatDocumentName: (name: string) => name,
}));
vi.mock('@service-storage/graphql-soup', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@service-storage/graphql-soup')>()),
  getGraphqlSoupCacheHost: () =>
    mocks.cacheEnabled
      ? {
          search: mocks.search,
          onCacheChanged: mocks.onCacheChanged,
          readRecordsByKeys: mocks.readRecordsByKeys,
          entityFilter: mocks.entityFilter,
          readQuery: mocks.readQuery,
          disabled: false,
        }
      : undefined,
}));

let dispose: (() => void) | undefined;
function setup<T>(fn: (source: QuickAccessContextValue) => T): T {
  return createRoot((cleanup) => {
    dispose = cleanup;
    return fn(createQuickAccessValue());
  });
}
function page(start: number, count: number, more = false): SearchCachePage {
  const documents: SearchDocumentWire[] = Array.from(
    { length: count },
    (_, i) => ({
      profile: 'quick-access-v1',
      recordKey: `GraphqlSoupDocument:${start + i}`,
      bucket: 'note',
      searchText: `Document ${start + i}`,
      timestampMs: 1,
      sourceHash: 'hash',
    })
  );
  return {
    documents,
    nextCursor: more
      ? {
          recordKey: `GraphqlSoupDocument:${start + count - 1}`,
          timestampMs: 1,
        }
      : null,
  };
}
// A list's `quick_access.search` span ends once it has handled every answer
// for its query, which tells a test that a superseded query's late answer was
// dropped.
const exporter = new InMemorySpanExporter();
trace.setGlobalTracerProvider(
  new BasicTracerProvider({
    spanProcessors: [new SimpleSpanProcessor(exporter)],
  })
);
beforeAll(() =>
  Telemetry.init({
    serviceName: 'test',
    environment: 'test',
    enabled: async () => true,
  })
);
const endedSearches = (query: string) =>
  exporter
    .getFinishedSpans()
    .filter(
      (span) =>
        span.name === 'quick_access.search' &&
        span.attributes['search.query_length'] === query.length
    ).length;

beforeEach(() => {
  exporter.reset();
  localDrafts.read = () => [];
  vi.clearAllMocks();
  vi.spyOn(document, 'visibilityState', 'get').mockReturnValue('visible');
  mocks.history = [];
  mocks.projectedPermission = undefined;
  mocks.projectedProperties = undefined;
  mocks.channels.mockReset().mockReturnValue([]);
  mocks.cachedChannels = () => [];
  mocks.projectedChannels = [];
  mocks.companies = [];
  mocks.crmContacts = [];
  mocks.initiatives = [];
  mocks.databases = [];
  mocks.schedules = [];
  // The viewer's own inbox: Quick Access lists cached threads only from it.
  mocks.emailLinks = () => [
    { id: 'inbox', email_address: 'viewer@example.com', is_primary: true },
  ];
  mocks.crmAllowed = () => true;
  mocks.cacheEnabled = true;
  mocks.queries = {};
  mocks.readRecordsByKeys.mockReset().mockResolvedValue({
    revision: INITIAL_CACHE_REVISION,
    records: [
      { recordKey: 'GraphqlSoupCrmCompany:company-1', record: cachedCompany },
    ],
  });
  mocks.search.mockReset().mockResolvedValue(page(0, 0));
  // Quick Access reads no query; a test checks that it never does.
  mocks.readQuery.mockReset().mockResolvedValue({ kind: 'miss' });
  // No cached thread is shared with the viewer unless a test says so.
  mocks.entityFilter.mockReset().mockResolvedValue({
    kind: 'mail-page',
    revision: INITIAL_CACHE_REVISION,
    keys: [],
    sortTimestamps: [],
    nextCursor: null,
    optimistic: false,
  });
  const listeners = new Set<CacheChangeListener>();
  mocks.changed = (changes) => {
    for (const callback of listeners) callback(INITIAL_CACHE_REVISION, changes);
  };
  mocks.onCacheChanged.mockImplementation(
    (callback: CacheChangeListener, _options: CacheChangeOptions) => {
      listeners.add(callback);
      return () => {
        listeners.delete(callback);
        mocks.unsubscribe();
      };
    }
  );
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  vi.useRealTimers();
  vi.restoreAllMocks();
});

const cachedCompany = {
  __typename: 'GraphqlSoupCrmCompany',
  name: 'Acme',
  teamId: 'team-1',
  hidden: false,
  domains: ['acme.example'],
  createdAt: '2025-01-01T00:00:00.000Z',
  updatedAt: '2025-01-02T00:00:00.000Z',
  viewedAt: null,
};
const companyHit: SearchDocumentWire = {
  profile: 'quick-access-v1',
  recordKey: 'GraphqlSoupCrmCompany:company-1',
  bucket: 'crm_company',
  searchText: 'acme | acme.example',
  timestampMs: Date.parse(cachedCompany.updatedAt),
  sourceHash: 'company-hash',
};
const cachedInitiative = {
  __typename: 'GraphqlSoupInitiative',
  displayName: 'Launch plan',
  metadata: {
    ownerId: 'owner',
    createdAt: '2025-01-01T00:00:00.000Z',
    updatedAt: '2025-01-02T00:00:00.000Z',
  },
};
const initiativeHit: SearchDocumentWire = {
  profile: 'quick-access-v1',
  recordKey: 'GraphqlSoupInitiative:initiative-1',
  bucket: 'initiative',
  searchText: 'launch plan',
  timestampMs: Date.parse(cachedInitiative.metadata.updatedAt),
  sourceHash: 'initiative-hash',
};
const restCompany: CrmCompanyEntity = {
  id: 'company-1',
  type: 'crm_company',
  name: 'Acme',
  teamId: 'team-1',
  ownerId: 'team-1',
  hidden: false,
  domains: [{ id: 'domain-1', companyId: 'company-1', domain: 'acme.example' }],
};

function cachedChannel(
  id: string,
  overrides: Partial<CachedGraphqlChannel> = {}
): CachedGraphqlChannel {
  return {
    id,
    name: id,
    ownerId: 'owner',
    channelType: 'public',
    participantIds: [],
    createdAt: '2026-08-01T00:00:00.000Z',
    updatedAt: '2026-08-02T00:00:00.000Z',
    ...overrides,
  };
}

function channelHit(channel: CachedGraphqlChannel): SearchDocumentWire {
  return {
    profile: 'quick-access-v1',
    recordKey: `GraphqlSoupChannel:${channel.id}`,
    bucket: channel.channelType === 'direct_message' ? 'dm' : 'channel',
    searchText: channel.name,
    timestampMs: Date.parse(channel.updatedAt),
    sourceHash: channel.id,
  };
}

const retainedHistory: HistoryItem[] = [
  {
    id: 'older-note',
    type: 'document',
    fileType: 'md',
    name: 'Older note',
    ownerId: 'owner',
    updatedAt: '2026-08-01T00:00:00.000Z',
  },
  {
    id: 'newer-note',
    type: 'document',
    fileType: 'md',
    name: 'Newer note',
    ownerId: 'owner',
    updatedAt: '2026-08-02T00:00:00.000Z',
  },
];
const retainedQueryData = {
  history: retainedHistory,
  channels: [
    {
      id: 'retained-channel',
      name: 'Retained channel',
      ownerId: 'owner',
      channelType: 'public',
      participantIds: [],
      createdAt: '2026-08-01T00:00:00.000Z',
      updatedAt: '2026-08-02T00:00:00.000Z',
    },
  ],
  'recently-viewed': [
    { id: 'older-note', viewedAt: '2026-08-03T00:00:00.000Z' },
  ],
};

const retainedListText = {
  history: `newer-note@${Date.parse('2026-08-02T00:00:00.000Z')},older-note@${Date.parse('2026-08-01T00:00:00.000Z')}`,
  channels: `retained-channel@${Date.parse('2026-08-02T00:00:00.000Z')}`,
  'recently-viewed': `older-note@${Date.parse('2026-08-03T00:00:00.000Z')},newer-note@${Date.parse('2026-08-02T00:00:00.000Z')}`,
};

function renderRetainedList(
  client: QueryClient,
  options?: QuickAccessListOptions
) {
  const Shell = () => {
    const quickAccess = useQuickAccess();
    const list = options ? quickAccess.useList(options) : quickAccess.useList();
    const node = document.createElement('main');
    node.dataset.testid = 'retained-shell';
    createRenderEffect(() => {
      node.dataset.loading = String(list.isLoading());
      node.textContent = list
        .items()
        .map((item) => `${item.id}@${item.sortTimestamp}`)
        .join(',');
    });
    return node;
  };
  return render(() =>
    createComponent(QueryClientProvider, {
      client,
      get children() {
        return createComponent(QuickAccessProvider, {
          get children() {
            return createComponent(Shell, {});
          },
        });
      },
    })
  );
}

describe('Quick Access source integration', () => {
  it('searches cached email threads through the search projection', async () => {
    mocks.search.mockResolvedValue({
      documents: [
        {
          profile: 'quick-access-v1',
          recordKey: 'GraphqlSoupEmailThread:thread-1',
          bucket: 'email',
          searchText: 'weekly update | teo | teo@example.com',
          timestampMs: 1,
          sourceHash: 'email-hash',
        },
      ],
      nextCursor: null,
    });
    mocks.readRecordsByKeys.mockResolvedValue({
      revision: INITIAL_CACHE_REVISION,
      records: [
        {
          recordKey: 'GraphqlSoupEmailThread:thread-1',
          record: {
            __typename: 'GraphqlSoupEmailThread',
            id: 'thread-1',
            name: 'Weekly update',
            ownerId: 'owner',
            createdAt: '2026-01-01T00:00:00Z',
            updatedAt: '2026-01-01T00:00:00Z',
            viewedAt: null,
            senderName: 'Teo',
            senderEmail: 'teo@example.com',
            linkId: 'inbox',
            isRead: true,
            isDraft: false,
            isImportant: false,
            inboxVisible: true,
          },
        },
      ],
    });
    const { source, list } = setup((source) => ({
      source,
      // The shared mobile/desktop entity source owns lists in a memo.
      list: createMemo(() =>
        source.useList({
          buckets: ['email'],
          searchTerm: () => 'teo',
        })
      ),
    }));
    await vi.waitFor(() => {
      expect(source.usesSearchProjection()).toBe(true);
      expect(
        list()
          .items()
          .map((item) => item.id)
      ).toEqual(['thread-1']);
    });
  });

  it("keeps a teammate's thread cached by a CRM page out of recents and typed search", async () => {
    // Opening a teammate's thread from a CRM record caches it (the thread
    // view reads over GraphQL); only the viewer's own inbox may reach Quick
    // Access.
    mocks.search.mockResolvedValue({
      documents: [
        {
          profile: 'quick-access-v1',
          recordKey: 'GraphqlSoupEmailThread:own-thread',
          bucket: 'email',
          searchText: 'acme renewal | viewer | viewer@example.com',
          timestampMs: 1,
          sourceHash: 'own-hash',
        },
        {
          profile: 'quick-access-v1',
          recordKey: 'GraphqlSoupEmailThread:teammate-thread',
          bucket: 'email',
          searchText: 'acme renewal quote | buyer | buyer@acme.example',
          timestampMs: 2,
          sourceHash: 'teammate-hash',
        },
      ],
      nextCursor: null,
    });
    mocks.readRecordsByKeys.mockResolvedValue({
      revision: INITIAL_CACHE_REVISION,
      records: [
        {
          recordKey: 'GraphqlSoupEmailThread:own-thread',
          record: {
            __typename: 'GraphqlSoupEmailThread',
            id: 'own-thread',
            name: 'Acme renewal',
            ownerId: 'viewer',
            createdAt: '2026-01-01T00:00:00Z',
            updatedAt: '2026-01-01T00:00:00Z',
            viewedAt: null,
            senderName: 'Viewer',
            senderEmail: 'viewer@example.com',
            linkId: 'inbox',
            isRead: true,
            isDraft: false,
            isImportant: false,
            inboxVisible: true,
          },
        },
        {
          recordKey: 'GraphqlSoupEmailThread:teammate-thread',
          record: {
            __typename: 'GraphqlSoupEmailThread',
            id: 'teammate-thread',
            name: 'Acme renewal quote',
            ownerId: 'teammate',
            createdAt: '2026-01-01T00:00:00Z',
            updatedAt: '2026-01-02T00:00:00Z',
            viewedAt: null,
            senderName: 'Buyer',
            senderEmail: 'buyer@acme.example',
            linkId: 'teammate-inbox',
            isRead: true,
            isDraft: false,
            isImportant: false,
            inboxVisible: true,
          },
        },
      ],
    });
    const { recents, typed } = setup((source) => ({
      recents: source.useList({ buckets: ['email'] }),
      typed: source.useList({ buckets: ['email'], searchTerm: () => 'acme' }),
    }));
    await vi.waitFor(() => {
      expect(recents.items().map((item) => item.id)).toContain('own-thread');
      expect(typed.items().map((item) => item.id)).toContain('own-thread');
    });
    expect(recents.items().map((item) => item.id)).toEqual(['own-thread']);
    expect(typed.items().map((item) => item.id)).toEqual(['own-thread']);
  });

  it("keeps a thread shared with the viewer in recents and typed search, and a teammate's unshared thread out", async () => {
    // Both live in another member's inbox; only the first is shared with the
    // viewer, which the cache's Mail Shared view admits.
    const thread = (id: string, name: string, linkId: string) => ({
      __typename: 'GraphqlSoupEmailThread',
      id,
      name,
      ownerId: 'teammate',
      createdAt: '2026-01-01T00:00:00Z',
      updatedAt: '2026-01-02T00:00:00Z',
      viewedAt: null,
      senderName: 'Buyer',
      senderEmail: 'buyer@acme.example',
      linkId,
      isRead: true,
      isDraft: false,
      isImportant: false,
      inboxVisible: true,
    });
    mocks.search.mockResolvedValue({
      documents: [
        {
          profile: 'quick-access-v1',
          recordKey: 'GraphqlSoupEmailThread:shared-thread',
          bucket: 'email',
          searchText: 'acme forecast | buyer | buyer@acme.example',
          timestampMs: 3,
          sourceHash: 'shared-hash',
        },
        {
          profile: 'quick-access-v1',
          recordKey: 'GraphqlSoupEmailThread:teammate-thread',
          bucket: 'email',
          searchText: 'acme renewal quote | buyer | buyer@acme.example',
          timestampMs: 2,
          sourceHash: 'teammate-hash',
        },
      ],
      nextCursor: null,
    });
    mocks.readRecordsByKeys.mockResolvedValue({
      revision: INITIAL_CACHE_REVISION,
      records: [
        {
          recordKey: 'GraphqlSoupEmailThread:shared-thread',
          record: thread('shared-thread', 'Acme forecast', 'teammate-inbox'),
        },
        {
          recordKey: 'GraphqlSoupEmailThread:teammate-thread',
          record: thread(
            'teammate-thread',
            'Acme renewal quote',
            'teammate-inbox'
          ),
        },
      ],
    });
    mocks.entityFilter.mockResolvedValue({
      kind: 'mail-page',
      revision: INITIAL_CACHE_REVISION,
      keys: ['GraphqlSoupEmailThread:shared-thread'],
      sortTimestamps: ['2026-01-02T00:00:00Z'],
      nextCursor: null,
      optimistic: false,
    });
    const { recents, typed } = setup((source) => ({
      recents: source.useList({ buckets: ['email'] }),
      typed: source.useList({ buckets: ['email'], searchTerm: () => 'acme' }),
    }));
    await vi.waitFor(() => {
      expect(recents.items().map((item) => item.id)).toEqual(['shared-thread']);
      expect(typed.items().map((item) => item.id)).toEqual(['shared-thread']);
    });
  });

  describe('while the share read is pending', () => {
    const thread = (id: string, linkId: string) => ({
      __typename: 'GraphqlSoupEmailThread',
      id,
      name: `Acme ${id}`,
      ownerId: linkId === 'inbox' ? 'viewer' : 'teammate',
      createdAt: '2026-01-01T00:00:00Z',
      updatedAt: '2026-01-02T00:00:00Z',
      viewedAt: null,
      senderName: 'Buyer',
      senderEmail: 'buyer@acme.example',
      linkId,
      isRead: true,
      isDraft: false,
      isImportant: false,
      inboxVisible: true,
    });
    const hit = (
      recordKey: string,
      bucket: SearchDocumentWire['bucket'],
      searchText: string
    ): SearchDocumentWire => ({
      profile: 'quick-access-v1',
      recordKey,
      bucket,
      searchText,
      timestampMs: 1,
      sourceHash: `${recordKey}-hash`,
    });
    const sharedPage = (keys: string[]) => ({
      kind: 'mail-page' as const,
      revision: INITIAL_CACHE_REVISION,
      keys,
      sortTimestamps: keys.map(() => '2026-01-02T00:00:00Z'),
      nextCursor: null,
      optimistic: false,
    });
    const listed = (list: { items: () => { id: string }[] }) =>
      list
        .items()
        .map((item) => item.id)
        .sort();
    beforeEach(() => {
      mocks.search.mockResolvedValue({
        documents: [
          hit(
            'GraphqlSoupEmailThread:shared-thread',
            'email',
            'acme shared-thread | buyer'
          ),
          hit('GraphqlSoupDocument:acme-notes', 'note', 'Acme notes'),
          hit(
            'GraphqlSoupEmailThread:own-thread',
            'email',
            'acme own-thread | buyer'
          ),
        ],
        nextCursor: null,
      });
      mocks.readRecordsByKeys.mockResolvedValue({
        revision: INITIAL_CACHE_REVISION,
        records: [
          {
            recordKey: 'GraphqlSoupEmailThread:shared-thread',
            record: thread('shared-thread', 'teammate-inbox'),
          },
          {
            recordKey: 'GraphqlSoupEmailThread:own-thread',
            record: thread('own-thread', 'inbox'),
          },
        ],
      });
    });

    it('lists the other buckets and own threads at once, then the shared thread when it answers', async () => {
      const answer =
        Promise.withResolvers<Awaited<ReturnType<CacheHost['entityFilter']>>>();
      mocks.entityFilter.mockReturnValue(answer.promise);
      const typed = setup((source) =>
        source.useList({
          buckets: ['note', 'email'],
          searchTerm: () => 'acme',
        })
      );
      await vi.waitFor(() =>
        expect(listed(typed)).toEqual(['acme-notes', 'own-thread'])
      );
      expect(typed.isSearching?.()).toBe(false);
      // It ranks with the typed search it completes.
      expect(mocks.entityFilter).toHaveBeenCalledExactlyOnceWith(
        expect.anything(),
        { priority: 'typed-search', signal: expect.any(AbortSignal) }
      );

      answer.resolve(sharedPage(['GraphqlSoupEmailThread:shared-thread']));
      await vi.waitFor(() =>
        expect(listed(typed)).toEqual([
          'acme-notes',
          'own-thread',
          'shared-thread',
        ])
      );
    });

    it('keeps a listed shared thread through a cache change until the new share read answers', async () => {
      const replay =
        Promise.withResolvers<Awaited<ReturnType<CacheHost['entityFilter']>>>();
      mocks.entityFilter
        .mockResolvedValueOnce(
          sharedPage(['GraphqlSoupEmailThread:shared-thread'])
        )
        .mockReturnValueOnce(replay.promise);
      const typed = setup((source) =>
        source.useList({
          buckets: ['note', 'email'],
          searchTerm: () => 'acme',
        })
      );
      await vi.waitFor(() =>
        expect(listed(typed)).toEqual([
          'acme-notes',
          'own-thread',
          'shared-thread',
        ])
      );
      await vi.waitFor(() => expect(typed.isLoading()).toBe(false));

      // The replay's own rows list before its share read answers.
      mocks.search.mockResolvedValue({
        documents: [
          hit(
            'GraphqlSoupEmailThread:shared-thread',
            'email',
            'acme shared-thread | buyer'
          ),
          hit(
            'GraphqlSoupEmailThread:own-thread',
            'email',
            'acme own-thread | buyer'
          ),
        ],
        nextCursor: null,
      });
      mocks.changed?.();
      await vi.waitFor(() => expect(listed(typed)).not.toContain('acme-notes'));
      expect(mocks.entityFilter).toHaveBeenCalledTimes(2);
      expect(listed(typed)).toEqual(['own-thread', 'shared-thread']);

      replay.resolve(sharedPage([]));
      await vi.waitFor(() => expect(typed.isLoading()).toBe(false));
      expect(listed(typed)).toEqual(['own-thread']);
    });

    it("drops a superseded query's share read and lists nothing from its answer", async () => {
      const [term, setTerm] = createSignal('acme');
      const first =
        Promise.withResolvers<Awaited<ReturnType<CacheHost['entityFilter']>>>();
      mocks.entityFilter
        .mockReturnValueOnce(first.promise)
        .mockResolvedValue(sharedPage([]));
      const typed = setup((source) =>
        source.useList({ buckets: ['note', 'email'], searchTerm: term })
      );
      await vi.waitFor(() =>
        expect(mocks.entityFilter).toHaveBeenCalledTimes(1)
      );
      const signal = mocks.entityFilter.mock.calls[0]?.[1]?.signal;
      expect(signal?.aborted).toBe(false);

      setTerm('acm');
      await vi.waitFor(() =>
        expect(mocks.entityFilter).toHaveBeenCalledTimes(2)
      );
      expect(signal?.aborted).toBe(true);
      await vi.waitFor(() =>
        expect(listed(typed)).toEqual(['acme-notes', 'own-thread'])
      );
      // The superseded query's search waits on its share read.
      expect(endedSearches('acme')).toBe(0);
      first.resolve(sharedPage(['GraphqlSoupEmailThread:shared-thread']));
      await vi.waitFor(() => expect(endedSearches('acme')).toBe(1));
      expect(listed(typed)).toEqual(['acme-notes', 'own-thread']);
    });
  });

  describe('before the links read answers', () => {
    const thread = (
      id: string,
      name: string,
      linkId: string,
      updatedAt: string
    ) => ({
      __typename: 'GraphqlSoupEmailThread',
      id,
      name,
      ownerId: linkId === 'inbox' ? 'viewer' : 'teammate',
      createdAt: '2026-01-01T00:00:00Z',
      updatedAt,
      viewedAt: null,
      senderName: linkId === 'inbox' ? 'Viewer' : 'Buyer',
      senderEmail:
        linkId === 'inbox' ? 'viewer@example.com' : 'buyer@acme.example',
      linkId,
      isRead: true,
      isDraft: false,
      isImportant: false,
      inboxVisible: true,
    });
    const THREADS: ReadRecordsByKeysResult = {
      revision: INITIAL_CACHE_REVISION,
      records: [
        {
          recordKey: 'GraphqlSoupEmailThread:own-thread',
          record: thread(
            'own-thread',
            'Acme renewal',
            'inbox',
            '2026-01-01T00:00:00Z'
          ),
        },
        {
          recordKey: 'GraphqlSoupEmailThread:teammate-thread',
          record: thread(
            'teammate-thread',
            'Acme renewal quote',
            'teammate-inbox',
            '2026-01-02T00:00:00Z'
          ),
        },
      ],
    };
    const NO_SHARES = {
      kind: 'mail-page' as const,
      revision: INITIAL_CACHE_REVISION,
      keys: [],
      sortTimestamps: [],
      nextCursor: null,
      optimistic: false,
    };
    // What the cache holds on `GraphqlUser:viewer`, as Mail accounts wrote it.
    const viewerRecord = (
      id: string,
      inboxIds: string[]
    ): ReadRecordsByKeysResult => ({
      revision: INITIAL_CACHE_REVISION,
      records: [
        {
          recordKey: 'GraphqlUser:viewer',
          record: { id, emailLinks: inboxIds.map((link) => ({ id: link })) },
        },
      ],
    });
    // The viewer's own thread and a teammate's (opened from a CRM page),
    // both matching "acme", and with `notes` a note that does too; `user`
    // answers the read of the viewer's record.
    function cachedAcme(
      user: () => Promise<ReadRecordsByKeysResult>,
      { notes = false } = {}
    ) {
      const hit = (
        recordKey: string,
        bucket: SearchDocumentWire['bucket'],
        searchText: string
      ): SearchDocumentWire => ({
        profile: 'quick-access-v1',
        recordKey,
        bucket,
        searchText,
        timestampMs: 1,
        sourceHash: `${recordKey}-hash`,
      });
      const page: SearchCachePage = {
        documents: [
          hit(
            'GraphqlSoupEmailThread:own-thread',
            'email',
            'acme renewal | viewer | viewer@example.com'
          ),
          hit(
            'GraphqlSoupEmailThread:teammate-thread',
            'email',
            'acme renewal quote | buyer | buyer@acme.example'
          ),
          ...(notes
            ? [hit('GraphqlSoupDocument:acme-notes', 'note', 'Acme notes')]
            : []),
        ],
        nextCursor: null,
      };
      mocks.search.mockResolvedValue(page);
      mocks.readRecordsByKeys.mockImplementation(
        async (args: ReadRecordsByKeysArgs) =>
          args.keys.includes('GraphqlUser:viewer') ? await user() : THREADS
      );
      return page;
    }
    const userReads = () =>
      mocks.readRecordsByKeys.mock.calls.filter(([args]) =>
        args.keys.includes('GraphqlUser:viewer')
      );
    const acme = (buckets: ('note' | 'email')[]) =>
      setup((source) => source.useList({ buckets, searchTerm: () => 'acme' }));
    const listed = (list: { items: () => { id: string }[] }) =>
      list
        .items()
        .map((item) => item.id)
        .sort();
    const pendingLinks = () => {
      const [links, setLinks] = createSignal<
        Pick<Link, 'id' | 'email_address' | 'is_primary'>[] | undefined
      >(undefined);
      mocks.emailLinks = links;
      return () =>
        setLinks([
          {
            id: 'inbox',
            email_address: 'viewer@example.com',
            is_primary: true,
          },
        ]);
    };

    it("lists the viewer's cached threads from the cache's record of their inboxes, and no teammate's", async () => {
      const answerLinks = pendingLinks();
      cachedAcme(async () => viewerRecord('viewer', ['inbox']));
      const list = acme(['email']);
      await vi.waitFor(() => expect(listed(list)).toEqual(['own-thread']));
      // The record the Mail views' owned scope reads, ranked with the typed
      // search it serves, and no query read queued behind writes.
      expect(userReads()).toEqual([
        [
          expect.objectContaining({
            fragmentName: 'QuickAccessViewerInboxesFields',
            keys: ['GraphqlUser:viewer'],
            priority: 'typed-search',
          }),
        ],
      ]);
      expect(mocks.readQuery).not.toHaveBeenCalled();
      // The teammate's thread was checked for a share, and has none.
      expect(mocks.entityFilter).toHaveBeenCalledOnce();

      // Once the links read answers it alone decides: the search runs again
      // and checks the teammate's thread without reading the record.
      const share =
        Promise.withResolvers<Awaited<ReturnType<CacheHost['entityFilter']>>>();
      mocks.entityFilter.mockReturnValueOnce(share.promise);
      answerLinks();
      await vi.waitFor(() =>
        expect(mocks.entityFilter).toHaveBeenCalledTimes(2)
      );
      expect(userReads()).toHaveLength(1);
      expect(listed(list)).toEqual(['own-thread']);
      share.resolve(NO_SHARES);
    });

    it("reads the viewer's record and checks shares at the default rank for a list with no query", async () => {
      pendingLinks();
      cachedAcme(async () => viewerRecord('viewer', ['inbox']));
      const list = setup((source) => source.useList({ buckets: ['email'] }));
      await vi.waitFor(() => expect(listed(list)).toEqual(['own-thread']));
      expect(userReads()).toHaveLength(1);
      expect(userReads()[0][0]).not.toHaveProperty('priority');
      expect(mocks.entityFilter).toHaveBeenCalledExactlyOnceWith(
        expect.anything(),
        { signal: expect.any(AbortSignal) }
      );
    });

    it('lists the other buckets while the record of the viewer inboxes is read, and their threads once it answers', async () => {
      pendingLinks();
      const user = Promise.withResolvers<ReadRecordsByKeysResult>();
      cachedAcme(() => user.promise, { notes: true });
      const list = acme(['note', 'email']);
      await vi.waitFor(() => expect(listed(list)).toEqual(['acme-notes']));
      expect(userReads()).toHaveLength(1);
      expect(mocks.entityFilter).not.toHaveBeenCalled();

      user.resolve(viewerRecord('viewer', ['inbox']));
      await vi.waitFor(() =>
        expect(listed(list)).toEqual(['acme-notes', 'own-thread'])
      );
      expect(mocks.entityFilter).toHaveBeenCalledOnce();
    });

    it("lists no cached thread from another account's record or while the cache holds none, then only their own once the links read answers", async () => {
      const answerLinks = pendingLinks();
      const answers = [
        viewerRecord('previous-viewer', ['inbox', 'teammate-inbox']),
        { revision: INITIAL_CACHE_REVISION, records: [] },
      ];
      const page = cachedAcme(
        async () => answers[userReads().length - 1] ?? answers[1]
      );
      const replay = Promise.withResolvers<SearchCachePage>();
      mocks.search
        .mockResolvedValueOnce(page)
        .mockResolvedValueOnce(page)
        .mockReturnValueOnce(replay.promise);
      const list = acme(['email']);
      await vi.waitFor(() => expect(userReads()).toHaveLength(1));
      // A cache change replays the search only once the last one, and the
      // read its rows waited on, are done: so is anything that read listed.
      mocks.changed?.();
      await vi.waitFor(() => expect(userReads()).toHaveLength(2));
      expect(listed(list)).toEqual([]);
      // So does the links read answering, here held at its search.
      answerLinks();
      await vi.waitFor(() => expect(mocks.search).toHaveBeenCalledTimes(3));
      expect(listed(list)).toEqual([]);
      expect(mocks.entityFilter).not.toHaveBeenCalled();

      replay.resolve(page);
      await vi.waitFor(() => expect(listed(list)).toEqual(['own-thread']));
      expect(userReads()).toHaveLength(2);
    });
  });

  it('keeps cached document order and fuzzy matches stable across typing and backspacing', async () => {
    const names = [
      'Seamus snip',
      'seamus todo',
      'seamus@macro.com taskium',
      'Some early afternoon music',
    ];
    mocks.history = names.map((name, index) => ({
      id: `mention-${index}`,
      name,
      type: 'document',
      fileType: 'md',
      ownerId: 'owner',
    }));
    const results: SearchCachePage = {
      documents: names.map((name, index) => ({
        profile: 'quick-access-v1',
        recordKey: `GraphqlSoupDocument:mention-${index}`,
        bucket: 'note',
        searchText: name.toLowerCase(),
        timestampMs: 1,
        sourceHash: 'hash',
      })),
      nextCursor: null,
    };
    mocks.search.mockResolvedValue(results);
    const [query, setQuery] = createSignal('seam');
    const snapshots: string[][] = [];
    const list = setup((source) => {
      const list = source.useList({ buckets: ['note'], searchTerm: query });
      createRenderEffect(() => {
        snapshots.push(list.items().map((item) => item.id));
      });
      return list;
    });
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    const expected = mocks.history.map((item) => item.id);
    expect(list.items().map((item) => item.id)).toEqual(expected);
    snapshots.length = 0;

    for (const term of ['seamu', 'seam', 'seamu']) {
      const pending = Promise.withResolvers<SearchCachePage>();
      mocks.search.mockReturnValueOnce(pending.promise);
      setQuery(term);
      expect(list.isLoading()).toBe(true);
      expect(list.items().map((item) => item.id)).toEqual(expected);
      pending.resolve(results);
      await vi.waitFor(() => expect(list.isLoading()).toBe(false));
      expect(list.items().map((item) => item.id)).toEqual(expected);
    }
    expect(snapshots.length).toBeGreaterThan(0);
    expect(snapshots.every((ids) => ids.join() === expected.join())).toBe(true);
  });

  it('matches typed words as unbroken runs only in a list that asks, in the cache and while it answers', async () => {
    const names = ['Seamus snip', 'Some early afternoon music'];
    mocks.history = names.map((name, index) => ({
      id: `mention-${index}`,
      name,
      type: 'document',
      fileType: 'md',
      ownerId: 'owner',
    }));
    const results: SearchCachePage = {
      documents: names.map((name, index) => ({
        profile: 'quick-access-v1',
        recordKey: `GraphqlSoupDocument:mention-${index}`,
        bucket: 'note',
        searchText: name.toLowerCase(),
        timestampMs: 1,
        sourceHash: 'hash',
      })),
      nextCursor: null,
    };
    mocks.search.mockResolvedValue(results);
    const [query, setQuery] = createSignal('seam');
    const lists = setup((source) => ({
      runs: source.useList({
        buckets: ['note'],
        searchTerm: query,
        unbrokenTermsOnly: true,
      }),
      loose: source.useList({ buckets: ['note'], searchTerm: query }),
    }));
    await vi.waitFor(() => {
      expect(lists.runs.isLoading()).toBe(false);
      expect(lists.loose.isLoading()).toBe(false);
    });
    const tokenMatches = mocks.search.mock.calls.map(
      ([args]) => args.tokenMatch
    );
    expect(tokenMatches).toContain('unbrokenRun');
    expect(tokenMatches).toContain(undefined);
    // The mock answers as a native engine older than `tokenMatch` would, with
    // the looser match's rows: the strict list still lists only its own.
    const ids = (list: typeof lists.runs) =>
      list.items().map((item) => item.id);
    expect(ids(lists.runs)).toEqual(['mention-0']);
    expect(ids(lists.loose)).toEqual(['mention-0', 'mention-1']);

    const pending = Promise.withResolvers<SearchCachePage>();
    mocks.search.mockReturnValue(pending.promise);
    setQuery('seamu');
    expect(ids(lists.runs)).toEqual(['mention-0']);
    expect(ids(lists.loose)).toEqual(['mention-0', 'mention-1']);
    pending.resolve(results);
    await vi.waitFor(() => expect(lists.runs.isLoading()).toBe(false));
    expect(ids(lists.runs)).toEqual(['mention-0']);
  });

  it('lets initially empty cached channels populate during hydration and replays the last change', async () => {
    const first = retainedQueryData.channels;
    const latest = [{ ...first[0], name: 'Updated channel' }];
    let finishFirst!: (data: typeof first) => void;
    let finishLatest!: (data: typeof first) => void;
    const fetch = vi
      .fn<() => Promise<typeof first>>()
      .mockResolvedValueOnce([])
      .mockReturnValueOnce(
        new Promise<typeof first>((resolve) => {
          finishFirst = resolve;
        })
      )
      .mockReturnValueOnce(
        new Promise<typeof first>((resolve) => {
          finishLatest = resolve;
        })
      );
    let query: UseQueryResult<unknown[]> | undefined;
    mocks.queries.channels = () =>
      (query = useQuery(() => ({
        queryKey: ['channel-burst'],
        queryFn: fetch,
        retry: false,
      })));
    const client = new QueryClient();
    const rendered = renderRetainedList(client, { buckets: ['channel', 'dm'] });
    try {
      await vi.waitFor(() => expect(query?.isSuccess).toBe(true));
      vi.useFakeTimers();
      mocks.changed?.();
      for (let i = 0; i < 8; i++) {
        mocks.changed?.();
        await vi.advanceTimersByTimeAsync(250);
      }
      expect(fetch).toHaveBeenCalledTimes(2);
      expect(rendered.getByTestId('retained-shell').dataset.loading).toBe(
        'false'
      );
      finishFirst(first);
      await vi.advanceTimersByTimeAsync(250);
      expect(rendered.getByTestId('retained-shell').textContent).toBe(
        retainedListText.channels
      );
      expect(fetch).toHaveBeenCalledTimes(3);
      finishLatest(latest);
      await vi.advanceTimersByTimeAsync(1000);
      expect(query?.data).toEqual(latest);
      expect(fetch).toHaveBeenCalledTimes(3);
      expect(rendered.getByTestId('retained-shell').dataset.loading).toBe(
        'false'
      );
    } finally {
      rendered.unmount();
      client.clear();
    }
  });

  it.each(['history', 'channels'] as const)(
    'reports loading while the %s fallback is initially pending',
    async (source) => {
      let finish!: (data: unknown[]) => void;
      mocks.queries[source] = () =>
        useQuery(() => ({
          queryKey: ['initial-loading', source],
          queryFn: () =>
            new Promise<unknown[]>((resolve) => {
              finish = resolve;
            }),
          retry: false,
        }));
      const client = new QueryClient();
      const rendered = renderRetainedList(client);
      try {
        const shell = rendered.getByTestId('retained-shell');
        await vi.waitFor(() => expect(shell.dataset.loading).toBe('true'));
        finish(retainedQueryData[source]);
        await vi.waitFor(() => expect(shell.dataset.loading).toBe('false'));
        expect(shell.textContent).toBe(retainedListText[source]);
      } finally {
        rendered.unmount();
        client.clear();
      }
    }
  );

  it.each(['history', 'channels'] as const)(
    'keeps settled empty search results idle during a background %s refetch',
    async (source) => {
      let finishRefresh!: (data: unknown[]) => void;
      const fetch = vi
        .fn<() => Promise<unknown[]>>()
        .mockResolvedValueOnce([])
        .mockReturnValueOnce(
          new Promise<unknown[]>((resolve) => {
            finishRefresh = resolve;
          })
        );
      let query: UseQueryResult<unknown[]> | undefined;
      mocks.queries[source] = () =>
        (query = useQuery(() => ({
          queryKey: ['empty-background-refresh', source],
          queryFn: fetch,
          retry: false,
        })));
      const client = new QueryClient();
      const rendered = renderRetainedList(client, {
        buckets: ['note'],
        searchTerm: () => 'no matching entities',
      });
      try {
        const shell = rendered.getByTestId('retained-shell');
        await vi.waitFor(() => expect(query?.isSuccess).toBe(true));
        await vi.waitFor(() => expect(shell.dataset.loading).toBe('false'));
        expect(shell.textContent).toBe('');
        const refresh = query!.refetch();
        await vi.waitFor(() => expect(query?.isRefetching).toBe(true));
        expect(shell.dataset.loading).toBe('false');
        expect(shell.textContent).toBe('');
        finishRefresh([]);
        await refresh;
        expect(shell.dataset.loading).toBe('false');
        expect(shell.textContent).toBe('');
      } finally {
        rendered.unmount();
        client.clear();
      }
    }
  );
  it('keeps known channels searchable before the cache has hydrated them', async () => {
    mocks.channels.mockReturnValue([
      directoryChannel('uncached-channel', {
        name: 'Planning',
        ownerId: 'owner',
        createdAt: '2026-08-01T00:00:00.000Z',
        updatedAt: '2026-08-02T00:00:00.000Z',
      }),
    ]);
    const [cached, setCached] = createSignal<CachedGraphqlChannel[]>([]);
    mocks.cachedChannels = cached;
    const list = setup((source) =>
      source.useList({ buckets: ['channel'], searchTerm: () => 'planning' })
    );

    expect(list.items().map((item) => item.id)).toEqual(['uncached-channel']);
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(list.items().map((item) => item.id)).toEqual(['uncached-channel']);

    setCached([
      cachedChannel('uncached-channel', {
        name: 'Planning',
        ownerId: 'cached-owner',
        participantIds: ['participant-1'],
        channelType: 'private',
        createdAt: '2026-07-01T00:00:00.000Z',
        interactedAt: '2026-08-03T00:00:00.000Z',
      }),
    ]);
    expect(list.items().map((item) => item.id)).toEqual(['uncached-channel']);
    expect(list.items()[0]).toMatchObject({
      data: {
        ownerId: 'cached-owner',
        participantIds: ['participant-1'],
        channelType: 'private',
        createdAt: '2026-07-01T00:00:00.000Z',
        interactedAt: '2026-08-03T00:00:00.000Z',
      },
    });
  });

  it('merges complete channels with cached channels and prefers cached metadata', async () => {
    const channel = cachedChannel('cached-channel');
    mocks.channels.mockReturnValue([
      directoryChannel(channel.id, {
        name: 'Previous name',
        ownerId: 'owner',
        createdAt: channel.createdAt,
        updatedAt: channel.updatedAt,
        viewedAt: '2026-08-03T00:00:00.000Z',
      }),
      directoryChannel('uncached-channel', {
        name: 'Planning',
        ownerId: 'owner',
        createdAt: channel.createdAt,
        updatedAt: channel.updatedAt,
      }),
    ]);
    mocks.cachedChannels = () => [channel];
    mocks.search.mockResolvedValue({
      documents: [channelHit(channel)],
      nextCursor: null,
    });
    const lists = setup((source) => [
      source.useList('channel'),
      source.useList({ buckets: ['channel'] }),
    ]);
    await vi.waitFor(() =>
      expect(lists.every((list) => !list.isLoading())).toBe(true)
    );
    for (const list of lists) {
      expect(list.items().map((item) => item.id)).toEqual([
        'cached-channel',
        'uncached-channel',
      ]);
      expect(list.items()[0].searchText).toBe(channel.name);
      expect(list.items()[0].sortTimestamp).toBe(
        Date.parse('2026-08-03T00:00:00.000Z')
      );
    }
  });

  it('loads channels beyond the recent query through cache search', async () => {
    const channels = Array.from({ length: 75 }, (_, i) =>
      cachedChannel(`channel-${i}`)
    );
    mocks.cachedChannels = () => channels.slice(0, 50);
    mocks.projectedChannels = channels;
    mocks.search.mockResolvedValue({
      documents: channels.map(channelHit),
      nextCursor: null,
    });
    const list = setup((source) => source.useList({ buckets: ['channel'] }));
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(list.items()).toHaveLength(75);
    expect(new Set(list.items().map((item) => item.id)).size).toBe(75);
    expect(list.items().some((item) => item.id === 'channel-74')).toBe(true);
  });

  it('uses projected channel metadata beyond the recent cache page while preserving live viewed recency', async () => {
    const [knownChannels, setKnownChannels] = createSignal<DirectoryChannel[]>([
      directoryChannel('renamed-channel', {
        name: 'Old planning name',
        ownerId: 'owner',
        createdAt: '2026-08-01T00:00:00.000Z',
        updatedAt: '2026-08-02T00:00:00.000Z',
        viewedAt: '2026-08-03T00:00:00.000Z',
      }),
    ]);
    mocks.channels.mockImplementation(knownChannels);
    const projectedChannel = cachedChannel('renamed-channel', {
      name: 'New planning name',
    });
    mocks.projectedChannels = [projectedChannel];
    mocks.search.mockResolvedValue({
      documents: [channelHit(projectedChannel)],
      nextCursor: null,
    });
    const list = setup((source) =>
      source.useList({ buckets: ['channel'], searchTerm: () => 'new planning' })
    );
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(list.items().map((item) => item.searchText)).toEqual([
      'New planning name',
    ]);
    expect(list.items()[0].sortTimestamp).toBe(
      Date.parse('2026-08-03T00:00:00.000Z')
    );

    setKnownChannels((channels) =>
      channels.map((channel) => ({
        ...channel,
        viewedAt: '2026-08-04T00:00:00.000Z',
      }))
    );
    expect(list.items().map((item) => item.searchText)).toEqual([
      'New planning name',
    ]);
    expect(list.items()[0].sortTimestamp).toBe(
      Date.parse('2026-08-04T00:00:00.000Z')
    );
  });

  it('sorts projected and known browse rows together using viewed recency', async () => {
    const projectedChannel = cachedChannel('older-channel', {
      viewedAt: '2026-08-01T00:00:00.000Z',
      updatedAt: '2026-08-04T00:00:00.000Z',
    });
    mocks.projectedChannels = [projectedChannel];
    mocks.history = [
      {
        id: 'recent-note',
        type: 'document',
        name: 'Recent note',
        fileType: 'md',
        ownerId: 'owner',
        viewedAt: '2026-08-03T00:00:00.000Z',
        updatedAt: '2026-08-05T00:00:00.000Z',
      },
    ];
    mocks.search.mockResolvedValue({
      documents: [channelHit(projectedChannel)],
      nextCursor: null,
    });
    const list = setup((source) =>
      source.useList({ buckets: ['note', 'channel'] })
    );
    expect(list.items().map((item) => item.id)).toEqual(['recent-note']);
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(list.items().map((item) => [item.id, item.sortTimestamp])).toEqual([
      ['recent-note', Date.parse('2026-08-03T00:00:00.000Z')],
      ['older-channel', Date.parse('2026-08-01T00:00:00.000Z')],
    ]);
  });

  it('keeps equal-recency browse rows in a stable order during hydration', async () => {
    mocks.cachedChannels = () => [
      cachedChannel('channel-b'),
      cachedChannel('channel-a'),
    ];
    mocks.search.mockResolvedValue({
      documents: [channelHit(cachedChannel('channel-b'))],
      nextCursor: null,
    });
    const list = setup((source) => source.useList({ buckets: ['channel'] }));
    const expected = ['channel-a', 'channel-b'];
    expect(list.items().map((item) => item.id)).toEqual(expected);
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(list.items().map((item) => item.id)).toEqual(expected);
    mocks.search.mockResolvedValue({
      documents: [channelHit(cachedChannel('channel-a'))],
      nextCursor: null,
    });
    mocks.changed?.();
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(list.items().map((item) => item.id)).toEqual(expected);
  });

  it('keeps equal-recency pages in cache record order across entity types', async () => {
    const channel = cachedChannel('z-channel', {
      updatedAt: cachedCompany.updatedAt,
    });
    mocks.projectedChannels = [channel];
    mocks.search
      .mockResolvedValueOnce({
        documents: [channelHit(channel)],
        nextCursor: {
          recordKey: `GraphqlSoupChannel:${channel.id}`,
          timestampMs: Date.parse(channel.updatedAt),
        },
      })
      .mockResolvedValueOnce({ documents: [companyHit], nextCursor: null });
    const list = setup((source) =>
      source.useList({ buckets: ['channel', 'crm_company'] })
    );
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(list.items().map((item) => item.id)).toEqual(['z-channel']);
    await list.loadMore();
    expect(list.items().map((item) => item.id)).toEqual([
      'z-channel',
      'company-1',
    ]);
  });

  it.each(
    (['history', 'channels', 'recently-viewed'] as const).flatMap((source) =>
      (['resolve', 'reject'] as const).map((settlement) => ({
        source,
        settlement,
      }))
    )
  )(
    'keeps the same app shell mounted while $source is pending and after $settlement',
    async ({ source, settlement }) => {
      let resolve!: (items: never[]) => void;
      let reject!: (error: Error) => void;
      const pending = new Promise<never[]>((finish, fail) => {
        resolve = finish;
        reject = fail;
      });
      let query: UseQueryResult<never[]> | undefined;
      mocks.queries[source] = () =>
        (query = useQuery(() => ({
          queryKey: ['shell-regression', source],
          queryFn: () => pending,
          retry: false,
          throwOnError: false,
        })));
      const client = new QueryClient();
      const Shell = () => {
        const list = useQuickAccess().useList();
        const node = document.createElement('main');
        node.dataset.testid = 'app-shell';
        createRenderEffect(() => {
          node.textContent = `Items: ${list.totalCount()}`;
        });
        return node;
      };
      const rendered = render(() =>
        createComponent(QueryClientProvider, {
          client,
          get children() {
            return createComponent(QuickAccessProvider, {
              get children() {
                return createComponent(Shell, {});
              },
            });
          },
        })
      );
      try {
        await vi.waitFor(() => expect(query?.isPending).toBe(true));
        const shell = rendered.getByTestId('app-shell');
        expect(shell.textContent).toBe('Items: 0');
        if (settlement === 'resolve') resolve([]);
        else reject(new Error('cache lookup failed'));
        await vi.waitFor(() =>
          expect(
            settlement === 'resolve' ? query?.isSuccess : query?.isError
          ).toBe(true)
        );
        expect(rendered.getByTestId('app-shell')).toBe(shell);
      } finally {
        rendered.unmount();
        client.clear();
      }
    }
  );

  it.each(['history', 'channels', 'recently-viewed'] as const)(
    'preserves %s items and ordering throughout a failed background refresh',
    async (source) => {
      if (source === 'recently-viewed') mocks.history = retainedHistory;
      const data = retainedQueryData[source];
      let rejectRefresh!: (error: Error) => void;
      const pendingRefresh = new Promise<unknown[]>((_resolve, reject) => {
        rejectRefresh = reject;
      });
      const fetch = vi
        .fn<() => Promise<unknown[]>>()
        .mockResolvedValueOnce(data)
        .mockReturnValueOnce(pendingRefresh);
      let query: UseQueryResult<unknown[]> | undefined;
      mocks.queries[source] = () =>
        (query = useQuery(() => ({
          queryKey: ['retained-refresh', source],
          queryFn: fetch,
          retry: false,
          throwOnError: false,
        })));
      const client = new QueryClient();
      const rendered = renderRetainedList(client);
      try {
        await vi.waitFor(() => expect(query?.isSuccess).toBe(true));
        const shell = rendered.getByTestId('retained-shell');
        const expected = retainedListText[source];
        expect(shell.textContent).toBe(expected);
        const refresh = query!.refetch();
        await vi.waitFor(() => expect(query?.isRefetching).toBe(true));
        expect(shell.dataset.loading).toBe('false');
        expect(shell.textContent).toBe(expected);
        rejectRefresh(new Error('cache refresh failed'));
        await refresh;
        await vi.waitFor(() => expect(query?.isRefetchError).toBe(true));
        expect(query?.isSuccess).toBe(false);
        expect(query?.data).toEqual(data);
        expect(rendered.getByTestId('retained-shell')).toBe(shell);
        expect(shell.textContent).toBe(expected);
      } finally {
        rendered.unmount();
        client.clear();
      }
    }
  );

  it.each(['history', 'channels', 'recently-viewed'] as const)(
    'shows %s placeholder data without suspending while a replacement is pending',
    async (source) => {
      if (source === 'recently-viewed') mocks.history = retainedHistory;
      let query: UseQueryResult<unknown[]> | undefined;
      mocks.queries[source] = () =>
        (query = useQuery<unknown[]>(() => ({
          queryKey: ['placeholder', source],
          queryFn: () => new Promise(() => {}),
          placeholderData: retainedQueryData[source],
          retry: false,
        })));
      const client = new QueryClient();
      const rendered = renderRetainedList(client);
      try {
        await vi.waitFor(() => expect(query?.isPlaceholderData).toBe(true));
        expect(query?.isFetching).toBe(true);
        expect(query?.isSuccess).toBe(true);
        expect(rendered.getByTestId('retained-shell').textContent).toBe(
          retainedListText[source]
        );
      } finally {
        rendered.unmount();
        client.clear();
      }
    }
  );

  it.each(['Acme', 'acme.example'])(
    'finds a cached CRM company absent from the REST feed by %s',
    async (query) => {
      mocks.search.mockResolvedValue({
        documents: [companyHit],
        nextCursor: null,
      });
      const list = setup((source) =>
        source.useList({ buckets: ['crm_company'], searchTerm: () => query })
      );
      await vi.waitFor(() => expect(list.items()).toHaveLength(1));
      expect(mocks.search).toHaveBeenCalledWith(
        expect.objectContaining({ buckets: ['crm_company'], query }),
        expect.anything()
      );
      expect(list.items()[0]).toMatchObject({
        id: 'company-1',
        kind: 'entity',
        bucket: 'crm_company',
        data: {
          type: 'crm_company',
          name: 'Acme',
          teamId: 'team-1',
          domains: [expect.objectContaining({ domain: 'acme.example' })],
        },
      });
      expect(list.totalCount()).toBe(1);
    }
  );

  it('finds a cached project absent from the REST feed', async () => {
    mocks.readRecordsByKeys.mockResolvedValue({
      revision: INITIAL_CACHE_REVISION,
      records: [
        {
          recordKey: 'GraphqlSoupInitiative:initiative-1',
          record: cachedInitiative,
        },
      ],
    });
    mocks.search.mockResolvedValue({
      documents: [initiativeHit],
      nextCursor: null,
    });
    const list = setup((source) =>
      source.useList({ buckets: ['initiative'], searchTerm: () => 'launch' })
    );
    await vi.waitFor(() => expect(list.items()).toHaveLength(1));
    expect(mocks.search).toHaveBeenCalledWith(
      expect.objectContaining({ buckets: ['initiative'], query: 'launch' }),
      expect.anything()
    );
    expect(list.items()[0]).toMatchObject({
      id: 'initiative-1',
      kind: 'entity',
      bucket: 'initiative',
      searchText: 'Launch plan',
      data: { type: 'initiative', name: 'Launch plan', ownerId: 'owner' },
    });
  });

  it('merges project cache hits with the REST feed without duplicates', async () => {
    mocks.initiatives = [
      {
        id: 'initiative-1',
        type: 'initiative',
        name: 'Launch plan',
        ownerId: 'owner',
        updatedAt: '2025-01-02T00:00:00.000Z',
      },
    ];
    mocks.search.mockResolvedValue({
      documents: [initiativeHit],
      nextCursor: null,
    });
    const list = setup((source) =>
      source.useList({ buckets: ['initiative'], searchTerm: () => 'launch' })
    );
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(list.items().map((item) => item.id)).toEqual(['initiative-1']);
  });

  it('shows a renamed project by its cached name while the REST feed is stale', async () => {
    mocks.initiatives = [
      {
        id: 'initiative-1',
        type: 'initiative',
        name: 'Old name',
        ownerId: 'owner',
        updatedAt: '2025-01-01T00:00:00.000Z',
      },
    ];
    mocks.readRecordsByKeys.mockResolvedValue({
      revision: INITIAL_CACHE_REVISION,
      records: [
        {
          recordKey: 'GraphqlSoupInitiative:initiative-1',
          record: cachedInitiative,
        },
      ],
    });
    mocks.search.mockResolvedValue({
      documents: [initiativeHit],
      nextCursor: null,
    });
    const list = setup((source) =>
      source.useList({ buckets: ['initiative'], searchTerm: () => 'launch' })
    );
    await vi.waitFor(() =>
      expect(list.items()[0]).toMatchObject({
        id: 'initiative-1',
        searchText: 'Launch plan',
        data: { name: 'Launch plan' },
      })
    );
    expect(list.items()).toHaveLength(1);
  });

  it('merges CRM cache hits with the REST feed without duplicates', async () => {
    mocks.companies = [restCompany];
    mocks.search.mockResolvedValue({
      documents: [companyHit],
      nextCursor: null,
    });
    const list = setup((source) =>
      source.useList({ buckets: ['crm_company'], searchTerm: () => 'Acme' })
    );
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(list.items()).toHaveLength(1);
    expect(list.items()[0].data).toMatchObject(restCompany);
  });

  it('excludes archived REST suggestions and includes restored companies', () => {
    mocks.cacheEnabled = false;
    mocks.companies = [{ ...restCompany, hidden: true }];
    const archived = setup((source) => source.useList('crm_company'));
    expect(archived.items()).toEqual([]);
    dispose?.();
    mocks.companies = [{ ...restCompany, hidden: false }];
    const restored = setup((source) => source.useList('crm_company'));
    expect(restored.items().map((item) => item.id)).toEqual(['company-1']);
  });

  it('preserves REST company mentions with the cache disabled', () => {
    mocks.cacheEnabled = false;
    mocks.companies = [restCompany];
    const list = setup((source) =>
      source.useList({
        buckets: ['crm_company'],
        searchTerm: () => 'acme.example',
      })
    );
    expect(list.items()).toHaveLength(1);
    expect(mocks.search).not.toHaveBeenCalled();
  });

  it('updates an open company list when the cache is hydrated', async () => {
    const list = setup((source) =>
      source.useList({ buckets: ['crm_company'] })
    );
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(list.items()).toEqual([]);
    mocks.search.mockResolvedValue({
      documents: [companyHit],
      nextCursor: null,
    });
    mocks.changed?.();
    await vi.waitFor(() => expect(list.items()).toHaveLength(1));
  });

  it('omits descriptions injected into local history without hiding notes, tasks or folders', async () => {
    mocks.history = [
      {
        id: 'description',
        type: 'document',
        name: 'Same title',
        ownerId: 'owner',
        fileType: 'md',
        subType: { type: 'initiative_description' },
      },
      {
        id: 'note',
        type: 'document',
        name: 'Same title',
        ownerId: 'owner',
        fileType: 'md',
      },
      {
        id: 'task',
        type: 'document',
        name: 'Same title',
        ownerId: 'owner',
        fileType: 'md',
        subType: { type: 'task', is_completed: false },
      },
      { id: 'folder', type: 'project', name: 'Same title', ownerId: 'owner' },
    ];
    const list = setup((source) =>
      source.useList({ buckets: ['note', 'task', 'project'] })
    );
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(
      list
        .items()
        .map((item) => item.id)
        .sort()
    ).toEqual(['folder', 'note', 'task']);
  });

  it('lists task projects from the REST feed with document hits while searching cached projects too', async () => {
    mocks.initiatives = [
      {
        type: 'initiative',
        id: 'initiative-1',
        name: 'Roadmap',
        ownerId: 'owner',
        updatedAt: '2025-01-02T00:00:00.000Z',
      },
    ];
    mocks.search.mockResolvedValue({
      documents: [
        {
          profile: 'quick-access-v1',
          recordKey: 'GraphqlSoupDocument:note-1',
          bucket: 'note',
          searchText: 'Roadmap notes',
          timestampMs: 1,
          sourceHash: 'hash',
        },
      ],
      nextCursor: null,
    });
    const list = setup((source) =>
      source.useList({
        buckets: BUCKET_COMBINATIONS.documents,
        searchTerm: () => 'roadmap',
      })
    );
    await vi.waitFor(() =>
      expect(list.items().map((item) => item.id)).toEqual(
        expect.arrayContaining(['note-1', 'initiative-1'])
      )
    );
    expect(
      list.items().find((item) => item.id === 'initiative-1')
    ).toMatchObject({ bucket: 'initiative', data: { type: 'initiative' } });
    expect(mocks.search).toHaveBeenCalledWith(
      expect.objectContaining({
        buckets: expect.arrayContaining(['initiative']),
      }),
      expect.anything()
    );
  });

  it('ignores email hydration and refreshes only the affected open list and source', async () => {
    const lists = setup((source) => ({
      notes: source.useList({ buckets: ['note'] }),
      channels: source.useList({ buckets: ['channel', 'dm'] }),
    }));
    await vi.waitFor(() =>
      expect(lists.notes.isLoading() || lists.channels.isLoading()).toBe(false)
    );
    mocks.search.mockClear();
    vi.useFakeTimers();
    for (let i = 0; i < 13; i++)
      mocks.changed?.({ searchChangedBuckets: ['email'] });
    mocks.changed?.({ searchChangedBuckets: [] });
    await vi.advanceTimersByTimeAsync(1000);
    expect(mocks.search).not.toHaveBeenCalled();
    expect(mocks.readRecordsByKeys).not.toHaveBeenCalled();
    expect(mocks.channelRefetch).not.toHaveBeenCalled();

    mocks.search.mockResolvedValue(page(0, 1));
    mocks.changed?.({ searchChangedBuckets: ['note'] });
    await vi.advanceTimersByTimeAsync(1000);
    expect(mocks.search).toHaveBeenCalledOnce();
    expect(mocks.search.mock.calls[0][0].buckets).toEqual(['note']);
    expect(lists.notes.items()).toHaveLength(1);
    expect(mocks.channelRefetch).not.toHaveBeenCalled();

    mocks.search.mockClear();
    mocks.changed?.({ searchChangedBuckets: ['channel'] });
    await vi.advanceTimersByTimeAsync(1000);
    expect(mocks.channelRefetch).toHaveBeenCalledOnce();
    expect(mocks.search).toHaveBeenCalledOnce();
    expect(mocks.search.mock.calls[0][0].buckets).toEqual(['channel', 'dm']);
  });

  it('leaves a disabled list idle through cache changes and searches once enabled', async () => {
    const [enabled, setEnabled] = createSignal(false);
    const list = setup((source) =>
      source.useList({ buckets: ['note'], searchTerm: () => '', enabled })
    );
    const subscriptions = mocks.onCacheChanged.mock.calls.length;
    vi.useFakeTimers();
    for (let i = 0; i < 20; i++)
      mocks.changed?.({ searchChangedBuckets: ['note'] });
    await vi.advanceTimersByTimeAsync(1000);
    expect(mocks.search).not.toHaveBeenCalled();

    mocks.search.mockResolvedValue(page(0, 1));
    setEnabled(true);
    await vi.advanceTimersByTimeAsync(0);
    expect(mocks.search).toHaveBeenCalledOnce();
    expect(list.items()).toHaveLength(1);
    expect(mocks.onCacheChanged).toHaveBeenCalledTimes(subscriptions + 1);

    mocks.changed?.({ searchChangedBuckets: ['note'] });
    await vi.advanceTimersByTimeAsync(1000);
    expect(mocks.search).toHaveBeenCalledTimes(2);
  });

  it('updates an open list on opted-in hydration notifications without changing its query', async () => {
    const list = setup((source) => source.useList({ buckets: ['note'] }));
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(list.items()).toEqual([]);
    expect(mocks.onCacheChanged).toHaveBeenCalledWith(expect.any(Function), {
      includeHydration: true,
    });
    mocks.search.mockResolvedValue(page(0, 1));
    mocks.changed?.();
    await vi.waitFor(() => expect(list.items()).toHaveLength(1));
    expect(mocks.channelRefetch).toHaveBeenCalledOnce();
    dispose?.();
    expect(mocks.unsubscribe).toHaveBeenCalledTimes(2);
  });

  it('keeps the listed rows when a cache change replays the same search result', async () => {
    mocks.search.mockResolvedValue(page(0, 1));
    const list = setup((source) => source.useList({ buckets: ['note'] }));
    await vi.waitFor(() => expect(list.items()).toHaveLength(1));
    const listed = list.items();
    const searches = mocks.search.mock.calls.length;

    mocks.changed?.();
    await vi.waitFor(() =>
      expect(mocks.search.mock.calls.length).toBeGreaterThan(searches)
    );
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));

    expect(list.items()).toBe(listed);
  });

  it('replaces cached task rows when only their grant changes', async () => {
    mocks.projectedPermission = 'EDIT';
    mocks.search.mockResolvedValue({
      documents: [{ ...page(0, 1).documents[0], bucket: 'task' }],
      nextCursor: null,
    });
    const list = setup((source) =>
      source.useList({ buckets: ['task'], documentPermissions: () => true })
    );
    await vi.waitFor(() => expect(list.items()).toHaveLength(1));
    const before = list.items()[0];
    expect(
      before.kind === 'entity' &&
        before.data.type === 'document' &&
        before.data.viewerPermission
    ).toMatchObject({ accessLevel: 'EDIT' });
    mocks.projectedPermission = 'VIEW';
    mocks.changed?.();
    await vi.waitFor(() => expect(list.items()[0]).not.toBe(before));
    const after = list.items()[0];
    expect(
      after.kind === 'entity' &&
        after.data.type === 'document' &&
        after.data.viewerPermission
    ).toMatchObject({ accessLevel: 'VIEW' });
    expect(mocks.search.mock.calls[0][0].limit).toBe(50);
  });

  it('refreshes task properties with grants without replacing cached names or timestamps', async () => {
    mocks.history = [
      {
        id: '0',
        type: 'document',
        name: 'Historical task',
        fileType: 'md',
        ownerId: 'owner',
        subType: { type: 'task', is_completed: false },
        updatedAt: '2025-01-01T00:00:00Z',
      },
    ];
    mocks.projectedPermission = 'EDIT';
    mocks.projectedProperties = [
      {
        id: 'status',
        definition: {
          id: SYSTEM_PROPERTY_IDS.STATUS,
          display_name: 'Status',
          data_type: 'SELECT_STRING',
          is_multi_select: false,
          specific_entity_type: null,
          is_metadata: false,
          is_system: true,
          owner: { scope: 'system' },
          created_at: '',
          updated_at: '',
        },
        value: {
          type: 'SelectOption',
          value: [PROPERTY_OPTION_IDS.STATUS.CANCELED],
        },
      },
    ];
    const unrelated: SoupProperty = {
      id: 'reference',
      definition: {
        id: 'unrelated',
        display_name: 'Reference',
        data_type: 'ENTITY',
        is_multi_select: false,
        specific_entity_type: null,
        is_metadata: false,
        is_system: false,
        owner: { scope: 'system' },
        created_at: '',
        updated_at: '',
      },
      value: { type: 'EntityReference', value: [] },
    };
    const cachedHistory = mocks.history[0];
    if (cachedHistory.type === 'document')
      cachedHistory.properties = [unrelated, ...mocks.projectedProperties];
    mocks.search.mockResolvedValue({
      documents: [{ ...page(0, 1).documents[0], bucket: 'task' }],
      nextCursor: null,
    });
    const list = setup((source) =>
      source.useList({ buckets: ['task'], documentPermissions: () => true })
    );
    await vi.waitFor(() =>
      expect(list.items()[0]).toMatchObject({
        data: { properties: [unrelated, mocks.projectedProperties?.[0]] },
      })
    );
    const before = list.items()[0];

    mocks.projectedPermission = 'VIEW';
    mocks.projectedProperties = [];
    mocks.changed?.();
    await vi.waitFor(() => expect(list.items()[0]).not.toBe(before));
    const after = list.items()[0];
    expect(after.kind === 'entity' && after.data).toMatchObject({
      name: 'Historical task',
      properties: [unrelated],
      viewerPermission: { accessLevel: 'VIEW' },
    });
    expect(after.timestamps).toEqual(before.timestamps);
  });

  it.each([501, 1002])(
    'keeps the current task grant outside recent history at %i cached rows',
    async (rowCount) => {
      mocks.history = [
        ...Array.from(
          { length: rowCount - 1 },
          (_, index): HistoryItem => ({
            id: String(index),
            type: 'document',
            name: `Recent ${index}`,
            fileType: 'md',
            ownerId: 'owner',
          })
        ),
        {
          id: 'outside-window',
          type: 'document',
          name: 'Older task',
          fileType: 'md',
          subType: { type: 'task', is_completed: false },
          ownerId: 'owner',
          viewerPermission: {
            __typename: 'GraphqlAccessLevelPermission',
            accessLevel: 'EDIT',
          },
        },
      ];
      mocks.projectedPermission = 'EDIT';
      mocks.search.mockResolvedValue({
        documents: [
          {
            ...page(0, 1).documents[0],
            recordKey: 'GraphqlSoupDocument:outside-window',
            bucket: 'task',
          },
        ],
        nextCursor: null,
      });
      const list = setup((source) =>
        source.useList({ buckets: ['task'], documentPermissions: () => true })
      );
      await vi.waitFor(() =>
        expect(list.items().map((item) => item.id)).toEqual(['outside-window'])
      );
      const before = list.items()[0];
      expect(
        before.kind === 'entity' &&
          before.data.type === 'document' &&
          before.data.viewerPermission
      ).toMatchObject({ accessLevel: 'EDIT' });

      mocks.projectedPermission = 'VIEW';
      mocks.changed?.();
      await vi.waitFor(() => {
        const task = list.items().find((item) => item.id === 'outside-window');
        expect(
          task?.kind === 'entity' &&
            task.data.type === 'document' &&
            task.data.viewerPermission
        ).toMatchObject({ accessLevel: 'VIEW' });
      });
      expect(list.items()[0]).not.toBe(before);
      expect(mocks.search.mock.calls[0][0].limit).toBe(50);
    }
  );
  it('keeps hidden lists stable and refreshes their latest state once on visibility', async () => {
    vi.useFakeTimers();
    const visibility = vi.spyOn(document, 'visibilityState', 'get');
    mocks.search.mockResolvedValue(page(0, 1));
    const list = setup((source) => source.useList({ buckets: ['note'] }));
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(list.items().map((item) => item.id)).toEqual(['0']);
    const initialCalls = mocks.search.mock.calls.length;

    visibility.mockReturnValue('hidden');
    document.dispatchEvent(new Event('visibilitychange'));
    mocks.search.mockResolvedValue(page(1, 1));
    mocks.changed?.();
    mocks.changed?.();
    await vi.advanceTimersByTimeAsync(1000);
    expect(mocks.search).toHaveBeenCalledTimes(initialCalls);
    expect(mocks.channelRefetch).not.toHaveBeenCalled();
    expect(list.items().map((item) => item.id)).toEqual(['0']);

    visibility.mockReturnValue('visible');
    document.dispatchEvent(new Event('visibilitychange'));
    await vi.waitFor(() =>
      expect(list.items().map((item) => item.id)).toEqual(['1'])
    );
    await vi.advanceTimersByTimeAsync(1000);
    expect(mocks.search).toHaveBeenCalledTimes(initialCalls + 1);
    expect(mocks.channelRefetch).toHaveBeenCalledOnce();
  });

  it('uses one shared scan budget when hundreds of projected rows duplicate history', async () => {
    mocks.history = Array.from({ length: 500 }, (_, i) => ({
      id: String(i),
      type: 'document',
      name: `Document ${i}`,
      fileType: 'md',
      ownerId: 'owner',
    }));
    mocks.search.mockImplementation(async (args) => {
      const start = args.cursor
        ? Number(args.cursor.recordKey.split(':')[1]) + 1
        : 0;
      const count = Math.min(50, 501 - start);
      return page(start, count, start + count < 501);
    });
    const list = setup((source) => source.useList({ buckets: ['note'] }));
    await vi.waitFor(() => expect(list.isLoading()).toBe(false));
    expect(list.items()).toHaveLength(500);
    expect(mocks.search).toHaveBeenCalledTimes(1);
    await list.loadMore();
    expect(mocks.search).toHaveBeenCalledTimes(1 + MAX_BROWSE_PAGES_PER_LOAD);
    expect(list.items()).toHaveLength(500);
    expect(list.hasMore()).toBe(true);
    await list.loadMore();
    expect(mocks.search).toHaveBeenCalledTimes(
      1 + MAX_BROWSE_PAGES_PER_LOAD * 2
    );
    await list.loadMore();
    expect(list.items()).toHaveLength(501);
    expect(list.hasMore()).toBe(false);
  });

  it('loads through pages duplicated in local history until list height can grow', async () => {
    mocks.history = Array.from({ length: 80 }, (_, i) => ({
      id: String(i),
      type: 'document',
      name: `Document ${i}`,
      fileType: 'md',
      ownerId: 'owner',
    }));
    mocks.search
      .mockResolvedValueOnce(page(0, 50, true))
      .mockResolvedValueOnce(page(50, 30, true))
      .mockResolvedValueOnce(page(80, 1));
    const list = setup((source) => source.useList({ buckets: ['note'] }));
    await vi.waitFor(() => expect(list.hasMore()).toBe(true));
    expect(list.items()).toHaveLength(80);
    await list.loadMore();
    expect(list.items()).toHaveLength(81);
    expect(list.totalCount()).toBe(81);
    expect(list.hasMore()).toBe(false);
    expect(mocks.search).toHaveBeenCalledTimes(3);
  });
});

describe('Quick Access shared sources', () => {
  it('follows recent channels closely only while a list reads the cache and once a minute otherwise, telling history the same', async () => {
    const [first, setFirst] = createSignal(false);
    const [second, setSecond] = createSignal(false);
    setup((source) => [
      source.useList('channel', 'dm'),
      source.useList({ buckets: ['channel', 'dm', 'note'], enabled: first }),
      source.useList({ buckets: ['note'], enabled: second }),
    ]);
    vi.useFakeTimers();

    mocks.changed?.();
    mocks.changed?.();
    await vi.advanceTimersByTimeAsync(1_000);
    expect(mocks.historyReading?.()).toBe(false);
    expect(mocks.channelRefetch).toHaveBeenCalledOnce();

    setFirst(true);
    await vi.advanceTimersByTimeAsync(1_500);
    expect(mocks.historyReading?.()).toBe(true);
    expect(mocks.channelRefetch).toHaveBeenCalledOnce();
    mocks.changed?.();
    await vi.advanceTimersByTimeAsync(0);
    expect(mocks.channelRefetch).toHaveBeenCalledTimes(2);

    setSecond(true);
    setFirst(false);
    expect(mocks.historyReading?.()).toBe(true);

    setSecond(false);
    mocks.changed?.();
    await vi.advanceTimersByTimeAsync(59_000);
    expect(mocks.historyReading?.()).toBe(false);
    expect(mocks.channelRefetch).toHaveBeenCalledTimes(2);
    await vi.advanceTimersByTimeAsync(1_000);
    expect(mocks.channelRefetch).toHaveBeenCalledTimes(3);
  });

  it('keeps a channel renamed after the cached list was read', async () => {
    const channel = cachedChannel('renamed-channel');
    mocks.cachedChannels = () => [channel];
    mocks.channels.mockReturnValue([
      directoryChannel(channel.id, {
        name: 'New name',
        ownerId: 'owner',
        createdAt: channel.createdAt,
        updatedAt: '2030-01-01T00:00:00.000Z',
      }),
    ]);
    const list = setup((source) => source.useList('channel'));
    await vi.waitFor(() =>
      expect(list.items().map((item) => item.searchText)).toEqual(['New name'])
    );
  });
});

describe('Soup search pool', () => {
  it('reads the cache only while a search holds the pool, and lists in-memory rows throughout', async () => {
    mocks.history = [
      {
        id: 'recent',
        type: 'document',
        fileType: 'md',
        name: 'Recent',
        ownerId: 'owner',
      },
    ];
    const [text, setText] = createSignal('');
    let host: Owner | null = null;
    const Host = () => {
      useSearchContext().entityPool(() => false);
      host = getOwner();
      return null;
    };
    const client = new QueryClient();
    const rendered = render(() =>
      createComponent(QueryClientProvider, {
        client,
        get children() {
          return createComponent(QuickAccessProvider, {
            get children() {
              return createComponent(SearchProvider, {
                get children() {
                  return createComponent(Host, {});
                },
              });
            },
          });
        },
      })
    );
    let pool: Accessor<SoupSearchPoolEntry[]> = () => [];
    let unmountSearch = () => {};
    runWithOwner(host, () =>
      createRoot((dispose) => {
        unmountSearch = dispose;
        pool = useSearchContext().entityPool(() => text().trim() !== '');
      })
    );
    const ids = () => pool().map((entry) => entry.data.id);
    try {
      mocks.changed?.();
      expect(mocks.search).not.toHaveBeenCalled();
      expect(ids()).toEqual(['recent']);

      mocks.search.mockResolvedValue(page(0, 1));
      setText('b');
      await vi.waitFor(() => expect(ids()).toContain('0'));
      expect(mocks.search).toHaveBeenCalledExactlyOnceWith(
        expect.objectContaining({
          buckets: [
            'channel',
            'dm',
            'chat',
            'document',
            'note',
            'project',
            'task',
          ],
          query: '',
        }),
        expect.anything()
      );

      setText('bu');
      setText('bud');
      expect(mocks.search).toHaveBeenCalledOnce();

      setText('');
      expect(mocks.unsubscribe).toHaveBeenCalledOnce();
      expect(ids()).toEqual(['recent']);

      setText('c');
      await vi.waitFor(() => expect(ids()).toContain('0'));
      expect(mocks.search).toHaveBeenCalledTimes(2);
      unmountSearch();
      expect(mocks.unsubscribe).toHaveBeenCalledTimes(2);
      mocks.changed?.();
      expect(mocks.search).toHaveBeenCalledTimes(2);
    } finally {
      rendered.unmount();
      client.clear();
    }
  });
});

describe('personal people windows', () => {
  it("passes a surface's list order to its people window, and none without one", () => {
    mocks.personPolicies = [];
    const order = [['teammates'], ['interacted', 'invited']];
    const [listPriority, setListPriority] = createSignal<
      string[][] | undefined
    >(order);
    setup((source) => [
      source.useList({
        buckets: ['person'],
        peopleMode: 'mention',
        peopleListPriority: listPriority,
      }),
      source.useList({ buckets: ['person'], peopleMode: 'command' }),
    ]);
    const [mention, command] = mocks.personPolicies;
    expect(mention()).toMatchObject({ mode: 'mention', listPriority: order });
    setListPriority(undefined);
    expect(mention().listPriority).toBeUndefined();
    expect(command()).toMatchObject({ mode: 'command' });
    expect(command().listPriority).toBeUndefined();
  });

  it('forwards recipient mode to the people window', () => {
    mocks.personPolicies = [];
    setup((source) => [
      source.useList({ buckets: ['person'], peopleMode: 'recipient' }),
      source.useList({ buckets: ['person'], peopleMode: 'property' }),
    ]);
    const [recipient, property] = mocks.personPolicies;
    expect(recipient()).toMatchObject({ mode: 'recipient' });
    expect(property()).toMatchObject({ mode: 'property' });
  });
});

describe('CRM contacts', () => {
  const contact: CrmContactEntity = {
    type: 'crm_contact',
    id: 'contact-1',
    name: 'Wile E. Coyote',
    ownerId: '',
    companyId: 'company-1',
    email: 'wile@acme.example',
    hidden: false,
    createdAt: '2026-08-01T00:00:00.000Z',
    updatedAt: '2026-08-03T00:00:00.000Z',
  };

  it('lists CRM contacts in their own bucket, apart from people', () => {
    mocks.crmContacts = [contact];
    const [contacts, people] = setup((source) => [
      source.useList('crm_contact'),
      source.useList('person'),
    ]);
    expect(contacts.items()).toEqual([
      expect.objectContaining({
        id: 'contact-1',
        bucket: 'crm_contact',
        searchText: 'Wile E. Coyote | wile@acme.example',
        data: contact,
      }),
    ]);
    expect(people.items()).toEqual([]);
  });

  it('searches contacts locally and in the normalized cache, by name or email', async () => {
    mocks.crmContacts = [contact];
    const list = setup((source) =>
      source.useList({ buckets: ['crm_contact'], searchTerm: () => 'wile@' })
    );
    expect(list.items().map((item) => item.id)).toEqual(['contact-1']);
    await vi.waitFor(() =>
      expect(mocks.search).toHaveBeenCalledWith(
        expect.objectContaining({ buckets: ['crm_contact'], query: 'wile@' }),
        expect.anything()
      )
    );
  });
});

describe('database command discovery', () => {
  it('merges Book Organizer into command search without any Soup history or cache hits', async () => {
    mocks.databases = [
      {
        database: {
          id: 'book-organizer',
          name: 'Book Organizer',
          owner_id: 'me',
          created_at: '2026-09-01T00:00:00Z',
          trashed_at: null,
          project_id: null,
        },
        grant: 'owner',
        tables: [],
      },
    ];
    const list = setup((source) =>
      source.useList({
        buckets: ['note', 'document', 'database'],
        searchTerm: () => 'Book Organizer',
      })
    );
    await vi.waitFor(() => expect(list.items()).toHaveLength(1));
    expect(list.items()[0]).toMatchObject({
      bucket: 'database',
      data: { type: 'database', name: 'Book Organizer' },
    });
    expect(mocks.history).toEqual([]);
  });
});

describe('routine command discovery', () => {
  it('finds a routine by name without any Soup history or cache hits', async () => {
    mocks.schedules = [
      {
        id: 'weekly-digest',
        name: 'Weekly digest',
        owner: 'me',
        enabled: true,
        created_at: '2026-09-01T00:00:00Z',
        updated_at: '2026-09-02T00:00:00Z',
      } as ScheduledAction,
    ];
    const list = setup((source) =>
      source.useList({
        buckets: ['routine'],
        searchTerm: () => 'digest',
      })
    );
    await vi.waitFor(() => expect(list.items()).toHaveLength(1));
    expect(list.items()[0]).toMatchObject({
      bucket: 'routine',
      data: { type: 'routine', name: 'Weekly digest' },
    });
  });
});

it('finds an unqueued first-use draft by title without a cached thread and retires it after sync', async () => {
  const [copies, setCopies] = createSignal<LocalDraft[]>([
    {
      key: 'local-draft',
      draftId: 'local-draft',
      threadId: 'local-thread',
      accountId: 'viewer',
      generation: 'generation',
      revision: 1,
      acknowledgedRevision: 0,
      content: { subject: 'Offline receipt' },
      attachments: [],
      status: 'dirty',
      updatedAt: 1,
    },
  ]);
  localDrafts.read = copies;
  const [term, setTerm] = createSignal('receipt');
  const { source, list, notes } = setup((source) => ({
    source,
    list: source.useList({ buckets: ['email'], searchTerm: term }),
    notes: source.useList({ buckets: ['note'], searchTerm: term }),
  }));
  expect(list.items().map((item) => item.id)).toEqual(['local-thread']);
  expect(source.getById('local-thread')?.data.name).toBe('Offline receipt');
  expect(notes.items()).toEqual([]);
  setTerm('unrelated');
  expect(list.items()).toEqual([]);
  setTerm('receipt');
  setCopies([{ ...copies()[0], status: 'synced', acknowledgedRevision: 1 }]);
  expect(list.items()).toEqual([]);
  expect(source.getById('local-thread')).toBeUndefined();
});

it('keeps a cached sender hit when the same thread has an unmatched local draft', async () => {
  localDrafts.read = () => [
    {
      key: 'reply',
      draftId: 'reply',
      threadId: 'thread-1',
      accountId: 'viewer',
      generation: 'generation',
      revision: 1,
      acknowledgedRevision: 0,
      content: { subject: 'Weekly update' },
      attachments: [],
      status: 'dirty',
      updatedAt: 1,
    },
  ];
  mocks.search.mockResolvedValue({
    documents: [
      {
        profile: 'quick-access-v1',
        recordKey: 'GraphqlSoupEmailThread:thread-1',
        bucket: 'email',
        searchText: 'weekly update | teo | teo@example.com',
        timestampMs: 1,
        sourceHash: 'hash',
      },
    ],
    nextCursor: null,
  });
  mocks.readRecordsByKeys.mockResolvedValue({
    revision: INITIAL_CACHE_REVISION,
    records: [
      {
        recordKey: 'GraphqlSoupEmailThread:thread-1',
        record: {
          __typename: 'GraphqlSoupEmailThread',
          id: 'thread-1',
          name: 'Weekly update',
          ownerId: 'viewer',
          createdAt: '2026-01-01T00:00:00Z',
          updatedAt: '2026-01-01T00:00:00Z',
          viewedAt: null,
          senderName: 'Teo',
          senderEmail: 'teo@example.com',
          linkId: 'inbox',
          isRead: true,
          isDraft: false,
          isImportant: false,
          inboxVisible: true,
        },
      },
    ],
  });
  const loaded = Promise.withResolvers<void>();
  const list = setup((source) => {
    const list = source.useList({
      buckets: ['email'],
      searchTerm: () => 'teo',
    });
    createRenderEffect(() => {
      if (!list.isLoading()) loaded.resolve();
    });
    return list;
  });
  await loaded.promise;
  expect(list.items().map((item) => item.id)).toEqual(['thread-1']);
  expect(list.items()[0].searchText).toContain('teo@example.com');
});

it('conceals CRM rows and excludes CRM search buckets after access is revoked', async () => {
  const [allowed, setAllowed] = createSignal(true);
  mocks.crmAllowed = allowed;
  mocks.companies = [restCompany];
  const list = setup((source) =>
    source.useList({
      buckets: ['crm_company', 'crm_contact'],
      searchTerm: () => 'acme',
    })
  );
  await vi.waitFor(() => expect(list.isLoading()).toBe(false));
  expect(list.items().map((item) => item.id)).toContain(restCompany.id);
  mocks.search.mockClear();
  setAllowed(false);
  expect(list.items()).toEqual([]);
  await vi.waitFor(() => expect(list.isLoading()).toBe(false));
  expect(
    mocks.search.mock.calls.every(
      ([args]) =>
        !args.buckets?.some(
          (bucket: string) =>
            bucket === 'crm_company' || bucket === 'crm_contact'
        )
    )
  ).toBe(true);
  setAllowed(true);
  await vi.waitFor(() =>
    expect(list.items().map((item) => item.id)).toContain(restCompany.id)
  );
});

it('hides cached CRM lookups while access is denied, without dropping them', () => {
  const [allowed, setAllowed] = createSignal(true);
  mocks.crmAllowed = allowed;
  mocks.cacheEnabled = false;
  mocks.companies = [restCompany];
  mocks.crmContacts = [
    {
      type: 'crm_contact',
      id: 'contact-1',
      name: 'Contact',
      ownerId: 'owner',
      companyId: restCompany.id,
      email: 'contact@example.com',
      hidden: false,
    },
  ];
  mocks.history = retainedHistory;
  const { source, list } = setup((source) => {
    const list = source.useList('crm_company', 'crm_contact', 'note');
    list.items();
    return { source, list };
  });
  expect(source.getById(restCompany.id)?.bucket).toBe('crm_company');
  expect(source.getById('contact-1')?.bucket).toBe('crm_contact');
  expect(source.getById('older-note')?.bucket).toBe('note');
  setAllowed(false);
  expect(source.getById(restCompany.id)).toBeUndefined();
  expect(source.getById('contact-1')).toBeUndefined();
  expect(list.items().some((item) => item.bucket.startsWith('crm_'))).toBe(
    false
  );
  expect(source.getById('older-note')?.bucket).toBe('note');
  setAllowed(true);
  list.items();
  expect(source.getById(restCompany.id)?.data).toMatchObject({
    name: restCompany.name,
  });
  expect(source.getById('contact-1')?.bucket).toBe('crm_contact');
  expect(source.getById('older-note')?.bucket).toBe('note');
});
