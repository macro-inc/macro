// The Chat sidebar's by-ID channel sections across a cache owner change: the
// rows a section renders never drop to none while the new owner, or the
// direct read its deadline starts, has not answered.
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import {
  createComponent,
  createComputed,
  createRoot,
  createSignal,
} from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { EntityFilterCacheArgs } from '../../lib/graphql-cache/protocol';
import { parseCacheRevision } from '../../lib/graphql-cache/protocol';

vi.mock('@service-storage/graphql-soup', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@service-storage/graphql-soup')>()),
  getGraphqlSoupClient: vi.fn(),
  getGraphqlSoupNetworkClient: vi.fn(),
  getGraphqlSoupCacheHost: vi.fn(),
  hasGraphqlCacheHost: () => true,
  graphqlSoupProjectionSupported: () => true,
  mapGraphqlSoupItem: (item: { id: string; channelName: string }) => ({
    type: 'channel',
    id: item.id,
    name: item.channelName,
  }),
}));
// Rows stay as the mapper above made them: the section keeps channel
// entities, and only their count matters here.
vi.mock('@queries/soup/transform-utils', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@queries/soup/transform-utils')>()),
  mapApiSoupItemToEntity: (item: unknown) => item,
  mapSoupPageToEntityList: (page: { items: unknown[] }) => page.items,
}));
vi.mock('@core/context/user', () => ({
  useUserId: () => () => 'user-1',
  useIsAuthenticated: () => () => true,
}));
vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return { queryClient: new QueryClient() };
});

import { CACHE_READ_DEADLINE_MS } from '@queries/cache-read';
import { useCachedChannelsByIds } from '@queries/channel/by-ids';
import {
  deferred,
  graphqlSoupPage,
  makeFakeClient,
} from '@queries/soup/graphql/by-id-read.test-helpers';
import {
  getGraphqlSoupCacheHost,
  getGraphqlSoupClient,
  getGraphqlSoupNetworkClient,
} from '@service-storage/graphql-soup';

const IDS = ['ch-1', 'ch-2'];
const row = (id: string, source = 'old owner') => ({
  __typename: 'GraphqlSoupChannel',
  id,
  channelName: `${source} ${id}`,
  createdAt: '2026-01-01T00:00:00Z',
  updatedAt: '2026-01-01T00:00:00Z',
});
/** A cache answer holding every channel the section asks for. */
const holdingAll = (source?: string) => ({
  kind: 'live-query',
  revision: parseCacheRevision('0'),
  reset: true,
  keys: IDS.map((id) => `GraphqlSoupChannel:${id}`),
  upserts: IDS.map((id) => ({
    recordKey: `GraphqlSoupChannel:${id}`,
    record: row(id, source),
  })),
  patches: [],
  removed: [],
  retainedKeys: [],
  optimistic: false,
});

/** The sidebar's by-ID section with a cache host whose owner a test replaces. */
function mountSection(answer: (owner: number) => Promise<unknown>) {
  const network = makeFakeClient();
  const wrapped = makeFakeClient();
  const generations = new Set<() => void>();
  let owner = 0;
  vi.mocked(getGraphqlSoupNetworkClient).mockReturnValue(network.client);
  vi.mocked(getGraphqlSoupClient).mockReturnValue(wrapped.client);
  vi.mocked(getGraphqlSoupCacheHost).mockReturnValue({
    liveQueries: true,
    currentRevision: async () => '0',
    entityFilter: (args: EntityFilterCacheArgs) =>
      args.liveQuery?.release
        ? Promise.resolve({ kind: 'unsupported' })
        : answer(owner),
    onCacheChanged: () => () => {},
    onCacheGenerationChanged: (changed: () => void) => {
      generations.add(changed);
      return () => generations.delete(changed);
    },
  } as unknown as ReturnType<typeof getGraphqlSoupCacheHost>);
  // Every row count the section renders, not only the settled one.
  const counts: number[] = [];
  const queryClient = new QueryClient();
  const mounted = createRoot((dispose) => {
    const [ids] = createSignal(IDS);
    let section!: ReturnType<typeof useCachedChannelsByIds>;
    createComponent(QueryClientProvider, {
      client: queryClient,
      get children() {
        section = useCachedChannelsByIds(ids, () => true);
        createComputed(() => counts.push(section.channels().length));
        return null;
      },
    });
    return {
      dispose: () => {
        dispose();
        queryClient.clear();
      },
      section,
    };
  });
  return {
    ...mounted,
    counts,
    network,
    /** A new cache owner: a new generation. */
    changeOwner: async () => {
      owner += 1;
      for (const changed of [...generations])
        if (generations.has(changed)) changed();
      await vi.advanceTimersByTimeAsync(0);
    },
  };
}

const names = (mounted: ReturnType<typeof mountSection>) =>
  mounted.section
    .channels()
    .map(({ name }) => name)
    .sort();

/** The counts from the first full answer on. */
const afterFirstAnswer = (counts: number[]) =>
  counts.slice(counts.indexOf(IDS.length));

describe('a by-ID channel section across a cache owner change', () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it('keeps the old owner’s rows until the new owner answers', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const replacement = deferred<void>();
    const section = mountSection(async (owner) => {
      if (owner === 0) return holdingAll();
      await replacement.promise;
      return holdingAll('new owner');
    });
    try {
      await vi.advanceTimersByTimeAsync(0);
      expect(section.section.channels().map(({ id }) => id)).toEqual(IDS);
      await section.changeOwner();
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS / 2);
      expect(section.section.channels()).toHaveLength(IDS.length);
      expect(names(section)).toEqual(['old owner ch-1', 'old owner ch-2']);
      replacement.resolve();
      await vi.advanceTimersByTimeAsync(0);
      expect(names(section)).toEqual(['new owner ch-1', 'new owner ch-2']);
      expect(afterFirstAnswer(section.counts)).not.toContain(0);
      expect(section.network.executions).toHaveLength(0);
    } finally {
      section.dispose();
    }
  });

  it('keeps the old owner’s rows while the deadline’s direct read is in flight', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const section = mountSection(async (owner) =>
      // The replacement owner never answers.
      owner > 0 ? new Promise(() => {}) : holdingAll()
    );
    try {
      await vi.advanceTimersByTimeAsync(0);
      expect(section.section.channels()).toHaveLength(IDS.length);
      await section.changeOwner();
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      expect(section.network.executions).toHaveLength(1);
      await vi.advanceTimersByTimeAsync(200);
      expect(names(section)).toEqual(['old owner ch-1', 'old owner ch-2']);
      section.network.executions[0].nextFromNetwork(
        graphqlSoupPage({
          items: IDS.map((id) => row(id, 'server')),
          next_cursor: null,
        })
      );
      await vi.advanceTimersByTimeAsync(0);
      expect(names(section)).toEqual(['server ch-1', 'server ch-2']);
      expect(afterFirstAnswer(section.counts)).not.toContain(0);
    } finally {
      section.dispose();
    }
  });
});
