import type { UrqlQueryOptions } from '@app/lib/urql-solid';
import type { CacheHost, ReadRecordsByKeysArgs } from '@graphql-cache/index';
import { INITIAL_CACHE_REVISION } from '@graphql-cache/index';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import type {
  ItemPreviewDetailsFieldsFragment,
  ItemPreviewFieldsFragment,
  ItemPreviewQuery,
  ItemPreviewQueryVariables,
  ItemPreviewsQuery,
} from '@service-storage/graphql/generated/graphql';
import { type Accessor, createRoot, createSignal } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const createUrqlQueryMock = vi.hoisted(() => vi.fn());
const getGraphqlSoupCacheHostMock = vi.hoisted(() => vi.fn());
const getGraphqlSoupClientMock = vi.hoisted(() => vi.fn());

vi.mock('@app/lib/urql-solid', () => ({
  createUrqlQuery: createUrqlQueryMock,
}));

vi.mock('@service-storage/client', () => ({ DEFAULT_ITEM_TYPE: 'document' }));

vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupCacheHost: getGraphqlSoupCacheHostMock,
  getGraphqlSoupClient: getGraphqlSoupClientMock,
}));
vi.mock('@queries/soup/graphql/record-fields', () => ({
  mapGraphqlProperties: (properties: unknown[]) => properties,
}));

import {
  createGraphqlItemPreviewQuery,
  getGraphqlItemPreview,
  graphqlRecordToPreview,
  isGraphqlPreviewItem,
  readCachedGraphqlItemPreviewFromHost,
  readCachedGraphqlPreviewsFromHost,
  setGraphqlPreviewFileType,
  setGraphqlPreviewName,
  setGraphqlPreviewOnCreate,
} from '../graphql';
import type { ItemEntity } from '../types';

type PreviewQueryOptions = UrqlQueryOptions<
  ItemPreviewQuery | ItemPreviewsQuery,
  ItemPreviewQueryVariables
>;

function trackPreviewBatches() {
  const options: PreviewQueryOptions[] = [];
  createUrqlQueryMock.mockImplementation(
    (getOptions: Accessor<PreviewQueryOptions>) => {
      options.push(getOptions());
      return {
        data: undefined,
        error: null,
        isError: false,
        isFetched: false,
        isFetching: false,
        isLoading: false,
        isEnabled: true,
        stale: false,
        refetch: vi.fn(async () => undefined),
      };
    }
  );
  return options;
}

beforeEach(() => {
  vi.useFakeTimers();
  getGraphqlSoupClientMock.mockReturnValue({});
  getGraphqlSoupCacheHostMock.mockReturnValue(undefined);
  createUrqlQueryMock.mockClear();
});
afterEach(() => vi.useRealTimers());

function cacheHost(
  read: (
    args: ReadRecordsByKeysArgs
  ) => Promise<Array<{ recordKey: string; record: unknown }>>
): Pick<CacheHost, 'readRecordsByKeys'> {
  return {
    readRecordsByKeys: async (args) => ({
      revision: INITIAL_CACHE_REVISION,
      records: await read(args),
    }),
  };
}

describe('GraphQL item previews', () => {
  it.each([
    { iconUrl: 'https://example.com/logo.png', customLogoFileId: null },
    {
      iconUrl: 'https://static.example/file/logo-1',
      customLogoFileId: 'logo-1',
    },
    { iconUrl: null, customLogoFileId: null },
  ])(
    'preserves the effective company logo in minimal previews: $iconUrl',
    ({ iconUrl, customLogoFileId }) => {
      const record = {
        __typename: 'GraphqlSoupCrmCompany',
        id: 'company-1',
        displayName: 'Example company',
        companyName: 'Example company',
        domains: ['example.com'],
        iconUrl,
        customLogoFileId,
      } satisfies ItemPreviewFieldsFragment;
      expect(graphqlRecordToPreview(record)).toMatchObject({
        type: 'crm_company',
        access: 'access',
        iconUrl,
        customLogoFileId,
      });
    }
  );

  it('discards a document cache preview that arrives after its authority epoch changed', async () => {
    let resolve!: (
      records: Array<{ recordKey: string; record: unknown }>
    ) => void;
    const read = vi.fn(
      () =>
        new Promise<Array<{ recordKey: string; record: unknown }>>((done) => {
          resolve = done;
        })
    );
    getGraphqlSoupCacheHostMock.mockReturnValue(cacheHost(read));
    trackPreviewBatches();
    const { query, dispose } = createRoot((dispose) => ({
      query: createGraphqlItemPreviewQuery(() => ({
        id: 'late-document',
        type: 'document',
      })),
      dispose,
    }));
    await vi.advanceTimersByTimeAsync(30);
    expect(read).toHaveBeenCalledTimes(1);
    const resolveOld = resolve;
    const retirement = Promise.withResolvers<void>();
    const transition = cacheSessionGeneration.transition(
      () => retirement.promise
    );
    try {
      resolveOld([
        {
          recordKey: 'GraphqlSoupDocument:late-document',
          record: {
            __typename: 'GraphqlSoupDocument',
            appearance: null,
            id: 'late-document',
            displayName: 'Old title',
            documentName: 'Old title',
            fileType: 'md',
            subType: null,
          },
        },
      ]);
      retirement.resolve();
      await transition;
      await vi.advanceTimersByTimeAsync(30);
      expect(query.data()).toBeUndefined();
    } finally {
      retirement.resolve();
      await transition;
      dispose();
    }
  });

  it('maps normalized document fields without the full Soup projection', () => {
    const record = {
      __typename: 'GraphqlSoupDocument',
      appearance: null,
      id: 'doc-1',
      displayName: 'Roadmap',
      documentName: 'Roadmap',
      fileType: 'md',
      subType: {
        __typename: 'GraphqlTaskSubType',
        isCompleted: true,
      },
    } satisfies ItemPreviewFieldsFragment;

    expect(graphqlRecordToPreview(record)).toEqual({
      id: 'doc-1',
      type: 'document',
      access: 'access',
      loading: false,
      rawName: 'Roadmap',
      name: 'Roadmap',
      fileType: 'md',
      subType: { type: 'task', is_completed: true },
      appearance: null,
    });
  });

  it('carries loaded-empty properties and permission on the preview', () => {
    const record = {
      __typename: 'GraphqlSoupDocument',
      appearance: null,
      id: 'task-1',
      displayName: 'Task',
      documentName: 'Task',
      fileType: 'md',
      subType: null,
      properties: [],
      taskDependencies: null,
      viewerPermission: {
        __typename: 'GraphqlAccessLevelPermission',
        accessLevel: 'EDIT',
      },
    } satisfies ItemPreviewDetailsFieldsFragment;
    expect(graphqlRecordToPreview(record)).toMatchObject({
      documentMetadata: { properties: [], canEdit: true },
    });
    expect(
      graphqlRecordToPreview({ ...record, viewerPermission: null })
    ).toMatchObject({ documentMetadata: { canEdit: false } });
  });

  it('shares a live rich query, keyed cache read, and refresh for multiple previews', async () => {
    const read = vi.fn(async () => []);
    getGraphqlSoupCacheHostMock.mockReturnValue(cacheHost(read));
    const [result, setResult] = createStore({
      data: undefined as ItemPreviewQuery | undefined,
      error: null,
      isError: false,
      isFetched: false,
      isFetching: true,
      isLoading: true,
      isEnabled: true,
      stale: false,
      refetch: vi.fn(async () => undefined),
    });
    createUrqlQueryMock.mockReturnValue(result);
    const { queries, dispose } = createRoot((dispose) => ({
      queries: ['one', 'two', 'one'].map((id) =>
        createGraphqlItemPreviewQuery(() => ({ id, type: 'document' }))
      ),
      dispose,
    }));
    try {
      expect(queries.every((q) => q.isLoading())).toBe(true);
      await vi.advanceTimersByTimeAsync(30);
      expect(createUrqlQueryMock).toHaveBeenCalledTimes(1);
      expect(read).toHaveBeenCalledTimes(1);
      const options = createUrqlQueryMock.mock.calls[0][0]();
      expect(options.query.definitions[0].name.value).toBe('ItemPreviews');
      expect(options.variables.input.initial.limit).toBe(2);
      const records = ['one', 'two'].map((id) => ({
        __typename: 'GraphqlSoupDocument' as const,
        appearance: null,
        id,
        displayName: id,
        documentName: id,
        fileType: 'md',
        subType: null,
      }));
      setResult({
        data: { user: { id: 'viewer', soup: { items: records } } },
        isFetched: true,
        isFetching: false,
        isLoading: false,
      });
      expect(queries.map((q) => q.data())).toMatchObject([
        { name: 'one' },
        { name: 'two' },
        { name: 'one' },
      ]);
      // Simulate a pushed normalized-cache update: all consumers remain live.
      setResult('data', 'user', 'soup', 'items', 0, 'displayName', 'Renamed');
      expect(queries[0].data()).toMatchObject({ name: 'Renamed' });
      expect(queries[2].data()).toMatchObject({ name: 'Renamed' });
      await Promise.all(queries.map((q) => q.refetch()));
      expect(result.refetch).toHaveBeenCalledTimes(1);
    } finally {
      dispose();
    }
  });

  it('treats a user envelope without soup items as unloaded, not a throw', async () => {
    const [result, setResult] = createStore({
      data: { user: { id: 'viewer' } } as ItemPreviewQuery,
      error: null,
      isError: false,
      isFetched: false,
      isFetching: true,
      isLoading: true,
      isEnabled: true,
      stale: false,
      refetch: vi.fn(async () => undefined),
    });
    createUrqlQueryMock.mockReturnValue(result);

    const { query, dispose } = createRoot((dispose) => ({
      query: createGraphqlItemPreviewQuery(() => ({
        id: 'doc-1',
        type: 'document',
      })),
      dispose,
    }));

    try {
      await vi.advanceTimersByTimeAsync(30);
      expect(query.data()).toBeUndefined();
      expect(query.shouldFallback()).toBe(false);
      setResult({
        isFetched: true,
        isFetching: false,
        isLoading: false,
      });
      expect(query.data()).toBeUndefined();
      expect(query.shouldFallback()).toBe(true);
    } finally {
      dispose();
    }
  });

  it('isolates missing records and partial errors within a heterogeneous batch', async () => {
    const [result] = createStore({
      data: {
        user: {
          id: 'viewer',
          soup: {
            items: [
              {
                __typename: 'GraphqlSoupProject' as const,
                id: 'same',
                displayName: 'Project',
                projectName: 'Project',
              },
              {
                __typename: 'GraphqlSoupDocument' as const,
                id: 'same',
                displayName: 'Document',
                documentName: 'Document',
                fileType: 'md',
                subType: null,
              },
            ],
          },
        },
      },
      error: new Error('A sibling resolver failed'),
      isError: true,
      isFetched: true,
      isFetching: false,
      isLoading: false,
      isEnabled: true,
      stale: false,
      refetch: vi.fn(async () => undefined),
    });
    createUrqlQueryMock.mockReturnValue(result);
    const { queries, dispose } = createRoot((dispose) => ({
      queries: [
        createGraphqlItemPreviewQuery(() => ({ id: 'same', type: 'document' })),
        createGraphqlItemPreviewQuery(() => ({ id: 'same', type: 'project' })),
        createGraphqlItemPreviewQuery(() => ({
          id: 'missing',
          type: 'document',
        })),
      ],
      dispose,
    }));
    await vi.advanceTimersByTimeAsync(30);
    expect(queries[0].data()).toMatchObject({ name: 'Document' });
    expect(queries[1].data()).toMatchObject({ name: 'Project' });
    expect(queries.map((query) => query.shouldFallback())).toEqual([
      false,
      false,
      true,
    ]);
    dispose();
    await queries[0].refetch();
    expect(result.refetch).not.toHaveBeenCalled();
  });

  it('uses a cached viewer-relative direct-message name when available', () => {
    const record = {
      __typename: 'GraphqlSoupChannel',
      id: 'channel-1',
      displayName: 'Jordan',
      channelDisplayName: null,
      channelType: 'DIRECT_MESSAGE',
    } satisfies ItemPreviewFieldsFragment;

    expect(graphqlRecordToPreview(record)).toMatchObject({
      type: 'channel',
      rawName: 'Jordan',
      channelType: 'direct_message',
    });
  });

  it('leaves unnamed direct messages on the viewer-relative REST path', () => {
    const record = {
      __typename: 'GraphqlSoupChannel',
      id: 'channel-1',
      displayName: null,
      channelDisplayName: null,
      channelType: 'DIRECT_MESSAGE',
    } satisfies ItemPreviewFieldsFragment;

    expect(graphqlRecordToPreview(record)).toBeUndefined();
  });

  it('maps an initiative record to a task project preview', () => {
    const record = {
      __typename: 'GraphqlSoupInitiative',
      appearance: null,
      id: 'initiative-1',
      displayName: 'Roadmap',
    } satisfies ItemPreviewFieldsFragment;

    expect(graphqlRecordToPreview(record)).toEqual({
      id: 'initiative-1',
      type: 'initiative',
      access: 'access',
      loading: false,
      rawName: 'Roadmap',
      name: 'Roadmap',
      appearance: null,
    });
  });

  it('reads the exact normalized key through the minimal fragment', async () => {
    const readRecordsByKeys = vi.fn(async (args: ReadRecordsByKeysArgs) => [
      {
        recordKey: args.keys[0],
        record: {
          __typename: 'GraphqlSoupProject',
          id: 'project-1',
          displayName: 'Launch',
          projectName: 'Launch',
        },
      },
    ]);

    await expect(
      readCachedGraphqlItemPreviewFromHost(cacheHost(readRecordsByKeys), {
        id: 'project-1',
        type: 'project',
      })
    ).resolves.toMatchObject({
      id: 'project-1',
      type: 'project',
      rawName: 'Launch',
    });

    expect(readRecordsByKeys).toHaveBeenCalledWith(
      expect.objectContaining({
        keys: ['GraphqlSoupProject:project-1'],
        fragmentName: 'ItemPreviewFields',
      })
    );
    expect(readRecordsByKeys.mock.calls[0]?.[0].document).not.toContain(
      'properties'
    );
  });

  it.each([1_000, 2_000])(
    'keeps offline company titles from a pre-logo cache bounded at %i records',
    async (population) => {
      const records = new Map(
        Array.from({ length: population }, (_, index) => [
          `GraphqlSoupCrmCompany:company-${index}`,
          {
            __typename: 'GraphqlSoupCrmCompany' as const,
            id: `company-${index}`,
            displayName: `Company ${index}`,
            companyName: `Company ${index}`,
            domains: ['example.com'],
          },
        ])
      );
      const complete = {
        __typename: 'GraphqlSoupCrmCompany' as const,
        id: 'current',
        displayName: 'Current',
        companyName: 'Current',
        domains: ['example.com'],
        iconUrl: 'https://example.com/logo.png',
        customLogoFileId: null,
      };
      const reads: ReadRecordsByKeysArgs[] = [];
      const host = cacheHost(async (args) => {
        reads.push(args);
        return args.keys.flatMap((recordKey) => {
          if (recordKey === 'GraphqlSoupCrmCompany:current') {
            return [{ recordKey, record: complete }];
          }
          // The real cache omits a row missing any selected scalar.
          const record = records.get(recordKey);
          return record && !args.document.includes('customLogoFileId')
            ? [{ recordKey, record }]
            : [];
        });
      });
      const items: ItemEntity[] = Array.from({ length: 50 }, (_, index) => ({
        id: `company-${index}`,
        type: 'crm_company',
      }));
      items.push(
        { id: 'current', type: 'crm_company' },
        { id: 'denied', type: 'crm_company' }
      );
      const previews = await readCachedGraphqlPreviewsFromHost(host, items);
      expect(previews.size).toBe(51);
      expect(previews.get('GraphqlSoupCrmCompany:company-0')).toMatchObject({
        name: 'Company 0',
        loading: false,
        iconUrl: undefined,
        customLogoFileId: undefined,
      });
      expect(previews.get('GraphqlSoupCrmCompany:current')).toMatchObject({
        iconUrl: complete.iconUrl,
      });
      expect(previews.has('GraphqlSoupCrmCompany:denied')).toBe(false);
      expect(reads.map((read) => read.keys.length)).toEqual([52, 51]);
      expect(reads[1].keys).not.toContain('GraphqlSoupCrmCompany:current');
      await expect(
        readCachedGraphqlItemPreviewFromHost(host, items[0])
      ).resolves.toMatchObject({ name: 'Company 0', loading: false });
    }
  );

  it('only rejoins a batch when entity identity changes', async () => {
    const options = trackPreviewBatches();
    const { setItem, dispose } = createRoot((dispose) => {
      const [item, setItem] = createSignal<ItemEntity>({ id: 'doc-1' });
      createGraphqlItemPreviewQuery(item);
      return { setItem, dispose };
    });
    try {
      expect(options).toHaveLength(0);
      await vi.advanceTimersByTimeAsync(30);
      expect(options).toHaveLength(1);

      setItem({ id: 'doc-1' });
      setItem({ id: 'doc-1', type: 'document' });
      await vi.advanceTimersByTimeAsync(30);
      expect(options).toHaveLength(1);

      setItem({ id: 'doc-2', type: 'document' });
      await vi.advanceTimersByTimeAsync(30);
      expect(options).toHaveLength(2);
      expect(
        options.at(-1)?.variables?.input.initial?.filters?.documentFilter
      ).toEqual({ literal: { id: 'doc-2' } });

      setItem({ id: 'doc-2', type: 'chat' });
      await vi.advanceTimersByTimeAsync(30);
      expect(options).toHaveLength(3);
      expect(
        options.at(-1)?.variables?.input.initial?.filters?.chatFilter
      ).toEqual({ literal: { chatId: 'doc-2' } });

      expect(options.at(-1)?.requestPolicy).toBe('cache-and-network');
    } finally {
      dispose();
    }
  });

  it('snapshots reactive props and preserves channel-message REST exceptions', async () => {
    const options = trackPreviewBatches();
    const { setItem, query, dispose } = createRoot((dispose) => {
      const [item, setItem] = createStore({
        id: 'channel-1',
        type: 'channel' as const,
        messageId: undefined as string | undefined,
      });
      const query = createGraphqlItemPreviewQuery(() => item);
      return { setItem, query, dispose };
    });
    try {
      await vi.advanceTimersByTimeAsync(30);
      expect(options).toHaveLength(1);
      expect(query.isEnabled()).toBe(true);

      setItem('id', 'channel-2');
      await vi.advanceTimersByTimeAsync(30);
      expect(options).toHaveLength(2);
      expect(
        options.at(-1)?.variables?.input.initial?.filters?.channelFilter
      ).toEqual({ literal: { channelId: 'channel-2' } });

      setItem('messageId', 'message-1');
      expect(query.isEnabled()).toBe(false);
      await vi.advanceTimersByTimeAsync(30);
      expect(options).toHaveLength(2);
      setItem('messageId', 'message-2');
      await vi.advanceTimersByTimeAsync(30);
      expect(options).toHaveLength(2);
      expect(query.isEnabled()).toBe(false);

      setItem('messageId', undefined);
      expect(query.isEnabled()).toBe(true);
      await vi.advanceTimersByTimeAsync(30);
      expect(options).toHaveLength(3);
    } finally {
      dispose();
    }
  });

  it('holds creation grace before the asynchronous cache seed is readable', async () => {
    vi.useFakeTimers();
    let finishWrite!: () => void;
    const write = new Promise<void>((resolve) => {
      finishWrite = resolve;
    });
    getGraphqlSoupCacheHostMock.mockReturnValue({
      disabled: false,
      writeQuery: () => write,
      readRecordsByKeys: async () => ({
        revision: INITIAL_CACHE_REVISION,
        records: [],
      }),
    });
    const [result] = createStore({
      data: undefined,
      error: null,
      isError: false,
      isFetched: true,
      isFetching: false,
      isLoading: false,
      isEnabled: true,
      stale: false,
      refetch: vi.fn(async () => undefined),
    });
    createUrqlQueryMock.mockReturnValue(result);

    try {
      const seed = setGraphqlPreviewOnCreate(
        {
          itemId: 'new-doc',
          itemType: 'document',
          name: 'New document',
          fileType: 'md',
        },
        'user-1',
        cacheSessionGeneration.capture()
      );

      createRoot((dispose) => {
        const query = createGraphqlItemPreviewQuery(() => ({
          id: 'new-doc',
          type: 'document',
        }));

        vi.advanceTimersByTime(30);
        expect(query.data()).toBeUndefined();
        expect(query.shouldFallback()).toBe(false);
        dispose();
      });

      finishWrite();
      await seed;
    } finally {
      vi.runAllTimers();
      vi.useRealTimers();
    }
  });

  it('keeps an established REST fallback selected during GraphQL refresh', () => {
    getGraphqlSoupCacheHostMock.mockReturnValue(undefined);
    const [result, setResult] = createStore({
      data: undefined as ItemPreviewQuery | undefined,
      error: null,
      isError: false,
      isFetched: true,
      isFetching: false,
      isLoading: false,
      isEnabled: true,
      stale: false,
      refetch: vi.fn(async () => undefined),
    });
    createUrqlQueryMock.mockReturnValue(result);

    createRoot((dispose) => {
      const query = createGraphqlItemPreviewQuery(() => ({
        id: 'missing-doc',
        type: 'document',
      }));

      vi.advanceTimersByTime(30);
      expect(query.shouldFallback()).toBe(true);
      setResult({ isFetching: true });
      expect(query.shouldFallback()).toBe(true);
      setResult({
        data: {
          user: {
            id: 'user-1',
            soup: {
              items: [
                {
                  __typename: 'GraphqlSoupDocument',
                  appearance: null,
                  id: 'missing-doc',
                  displayName: 'Now available',
                  documentName: 'Now available',
                  fileType: 'md',
                  subType: null,
                },
              ],
            },
          },
        },
        isFetched: true,
        isFetching: false,
      });
      expect(query.shouldFallback()).toBe(false);
      dispose();
    });
  });

  it('returns from REST fallback when a delayed cache read succeeds', async () => {
    let finishRead!: (
      records: Array<{ recordKey: string; record: unknown }>
    ) => void;
    const read = new Promise<Array<{ recordKey: string; record: unknown }>>(
      (resolve) => {
        finishRead = resolve;
      }
    );
    getGraphqlSoupCacheHostMock.mockReturnValue(cacheHost(() => read));
    const [result] = createStore({
      data: undefined as ItemPreviewQuery | undefined,
      error: { networkError: new Error('offline') },
      isError: true,
      isFetched: true,
      isFetching: false,
      isLoading: false,
      isEnabled: true,
      stale: false,
      refetch: vi.fn(async () => undefined),
    });
    createUrqlQueryMock.mockReturnValue(result);

    const { query, dispose } = createRoot((dispose) => ({
      query: createGraphqlItemPreviewQuery(() => ({
        id: 'cached-doc',
        type: 'document',
      })),
      dispose,
    }));

    try {
      await vi.advanceTimersByTimeAsync(30);
      expect(query.shouldFallback()).toBe(true);
      finishRead([
        {
          recordKey: 'GraphqlSoupDocument:cached-doc',
          record: {
            __typename: 'GraphqlSoupDocument',
            id: 'cached-doc',
            displayName: 'Cached document',
            documentName: 'Cached document',
            fileType: 'md',
            subType: null,
          },
        },
      ]);

      await vi.waitFor(() => {
        expect(query.data()).toMatchObject({ name: 'Cached document' });
        expect(query.shouldFallback()).toBe(false);
      });
    } finally {
      dispose();
    }
  });

  it('bypasses cached access state for security-sensitive lookups', async () => {
    getGraphqlSoupCacheHostMock.mockClear();
    const query = vi.fn(() => ({
      toPromise: async () => ({
        data: {
          user: {
            soup: {
              items: [
                {
                  __typename: 'GraphqlSoupDocument',
                  id: 'doc-1',
                  displayName: 'Roadmap',
                  documentName: 'Roadmap',
                  fileType: 'md',
                  subType: null,
                },
              ],
            },
          },
        },
      }),
    }));
    getGraphqlSoupClientMock.mockReturnValue({ query });

    await expect(
      getGraphqlItemPreview(
        { id: 'doc-1', type: 'document' },
        { requireFresh: true }
      )
    ).resolves.toMatchObject({ access: 'access', name: 'Roadmap' });

    expect(getGraphqlSoupCacheHostMock).not.toHaveBeenCalled();
    expect(query).toHaveBeenCalledWith(expect.anything(), expect.anything(), {
      requestPolicy: 'network-only',
    });
  });

  it.each([
    { type: 'document', nameKey: 'documentName' },
    { type: 'chat', nameKey: 'chatName' },
    { type: 'project', nameKey: 'projectName' },
    { type: 'channel', nameKey: 'channelDisplayName' },
    { type: 'call', nameKey: 'customName' },
    { type: 'crm_company', nameKey: 'companyName' },
    { type: 'email', nameKey: 'emailName' },
  ] as const)(
    'optimistic $type rename writes $nameKey, not only displayName',
    async ({ type, nameKey }) => {
      const writes: Parameters<CacheHost['writeQuery']>[0][] = [];
      getGraphqlSoupCacheHostMock.mockReturnValue({
        disabled: false,
        writeQuery: async (write: Parameters<CacheHost['writeQuery']>[0]) => {
          writes.push(write);
        },
      });

      await setGraphqlPreviewName(
        { id: 'rename-target', type },
        'Renamed',
        'viewer'
      );

      expect(writes).toHaveLength(1);
      const write = writes[0];
      const data = write.data as {
        user: { soup: { items: Array<Record<string, unknown>> } };
      };
      const target = data.user.soup.items.find(
        (item) => item.id === 'rename-target'
      );
      expect(target).toMatchObject({
        displayName: 'Renamed',
        [nameKey]: 'Renamed',
      });
    }
  );

  it('writes optimistic patches and complete creation records to normalized cache', async () => {
    vi.useFakeTimers();
    const writeQuery = vi.fn(async () => undefined);
    getGraphqlSoupCacheHostMock.mockReturnValue({
      disabled: false,
      writeQuery,
    });

    try {
      await setGraphqlPreviewName(
        { id: 'doc-1', type: 'document' },
        'Renamed',
        'user-1'
      );
      await setGraphqlPreviewFileType('doc-1', 'pdf', 'user-1');
      await setGraphqlPreviewOnCreate(
        {
          itemId: 'doc-2',
          itemType: 'document',
          name: 'Created',
          fileType: 'md',
          subType: { type: 'task', is_completed: false },
        },
        'user-1',
        cacheSessionGeneration.capture()
      );

      expect(writeQuery).toHaveBeenNthCalledWith(
        1,
        expect.objectContaining({
          operationName: 'ItemPreviewNameCacheWrite',
          data: {
            user: {
              id: 'user-1',
              soup: {
                items: [
                  expect.objectContaining({
                    __typename: 'GraphqlSoupDocument',
                    id: 'doc-1',
                    displayName: 'Renamed',
                  }),
                ],
              },
            },
          },
        })
      );
      expect(writeQuery).toHaveBeenNthCalledWith(
        2,
        expect.objectContaining({
          operationName: 'ItemPreviewFileTypeCacheWrite',
          data: {
            user: {
              id: 'user-1',
              soup: {
                items: [
                  {
                    __typename: 'GraphqlSoupDocument',
                    id: 'doc-1',
                    fileType: 'pdf',
                  },
                ],
              },
            },
          },
        })
      );
      expect(writeQuery).toHaveBeenNthCalledWith(
        3,
        expect.objectContaining({
          operationName: 'ItemPreview',
          data: {
            user: {
              id: 'user-1',
              soup: {
                items: [
                  expect.objectContaining({
                    __typename: 'GraphqlSoupDocument',
                    id: 'doc-2',
                    displayName: 'Created',
                    documentName: 'Created',
                    fileType: 'md',
                    subType: {
                      __typename: 'GraphqlTaskSubType',
                      isCompleted: false,
                    },
                  }),
                ],
              },
            },
          },
        })
      );
    } finally {
      vi.runAllTimers();
      vi.useRealTimers();
    }
  });

  it('maps a database row record with title, coordinates, and parent appearance', () => {
    const record = {
      __typename: 'GraphqlSoupDatabaseRow',
      id: 'row-1',
      displayName: 'Enterprise Renewal',
      tableId: 'table-1',
      databaseId: 'database-1',
      tableName: 'Deals',
      databaseName: 'CRM',
      databaseAppearance: {
        icon: { kind: 'emoji', value: '💼' },
        color: 'blue',
      },
    } satisfies ItemPreviewFieldsFragment;

    expect(graphqlRecordToPreview(record)).toEqual({
      id: 'row-1',
      type: 'database_row',
      access: 'access',
      loading: false,
      rawName: 'Enterprise Renewal',
      name: 'Enterprise Renewal',
      tableId: 'table-1',
      databaseId: 'database-1',
      tableName: 'Deals',
      databaseName: 'CRM',
      appearance: { icon: { kind: 'emoji', value: '💼' }, color: 'blue' },
    });

    expect(
      graphqlRecordToPreview({
        ...record,
        displayName: null,
        databaseAppearance: null,
      })
    ).toMatchObject({
      type: 'database_row',
      rawName: '',
      name: 'Untitled row',
      appearance: null,
    });

    expect(
      graphqlRecordToPreview({ ...record, databaseId: '' })
    ).toBeUndefined();
    expect(graphqlRecordToPreview({ ...record, tableId: '' })).toBeUndefined();
  });

  it('clears a stale cached database row preview when the server answers without it', async () => {
    const read = vi.fn(async () => [
      {
        recordKey: 'GraphqlSoupDatabaseRow:revoked-row',
        record: {
          __typename: 'GraphqlSoupDatabaseRow' as const,
          id: 'revoked-row',
          displayName: 'Stale row title',
          tableId: 'table-1',
          databaseId: 'database-1',
          tableName: 'Deals',
          databaseName: 'CRM',
          databaseAppearance: null,
        },
      },
    ]);
    getGraphqlSoupCacheHostMock.mockReturnValue(cacheHost(read));
    const [result, setResult] = createStore({
      data: undefined as ItemPreviewQuery | undefined,
      error: null,
      isError: false,
      isFetched: false,
      isFetching: true,
      isLoading: true,
      isEnabled: true,
      stale: false,
      refetch: vi.fn(async () => undefined),
    });
    createUrqlQueryMock.mockReturnValue(result);

    const { query, dispose } = createRoot((dispose) => ({
      query: createGraphqlItemPreviewQuery(() => ({
        id: 'revoked-row',
        type: 'database_row',
      })),
      dispose,
    }));

    try {
      await vi.advanceTimersByTimeAsync(30);
      await vi.waitFor(() => {
        expect(query.data()).toMatchObject({
          type: 'database_row',
          name: 'Stale row title',
        });
      });
      expect(query.shouldFallback()).toBe(false);

      // Authoritative network response omits the revoked/deleted row.
      setResult({
        data: { user: { id: 'viewer', soup: { items: [] } } },
        isFetched: true,
        isFetching: false,
        isLoading: false,
        stale: false,
      });

      expect(query.data()).toBeUndefined();
      expect(query.shouldFallback()).toBe(true);
    } finally {
      dispose();
    }
  });

  it('keeps unsupported and enriched preview variants off GraphQL', () => {
    expect(
      isGraphqlPreviewItem({ id: 'event-1', type: 'calendar_event' })
    ).toBe(false);
    expect(
      isGraphqlPreviewItem({
        id: 'channel-1',
        type: 'channel',
        messageId: 'message-1',
      })
    ).toBe(false);
    expect(isGraphqlPreviewItem({ id: 'doc-1', type: 'document' })).toBe(true);
    expect(isGraphqlPreviewItem({ id: 'row-1', type: 'database_row' })).toBe(
      true
    );
  });
});
