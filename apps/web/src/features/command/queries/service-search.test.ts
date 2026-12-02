import type { EntityData } from '@entity';
import { isSearchEntity, type WithSearch } from '@entity/types/search';
import { createRoot } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  serviceResultBucket,
  serviceResultItem,
  useCommandServiceSearch,
} from './service-search';

/** A search query stand-in: its state, how often its data was read, and the
 * request it was given. */
const mocks = vi.hoisted(() => ({
  serviceOn: true,
  reads: 0,
  state: { isPending: true, isFetching: true, isPlaceholderData: false },
  data: undefined as unknown,
  request: undefined as
    | (() => { body: { query?: string; search_on?: string } })
    | undefined,
  enabled: undefined as (() => { enabled?: boolean }) | undefined,
}));
vi.mock('@core/constant/featureFlags', () => ({
  get ENABLE_SEARCH_SERVICE() {
    return mocks.serviceOn;
  },
}));
vi.mock('@queries/soup/search', () => ({
  validateSearchServiceText: (text: string) =>
    text.replaceAll('"', '').trim().length > 0,
  useSearchSoupQuery: (
    request: NonNullable<typeof mocks.request>,
    options: NonNullable<typeof mocks.enabled>
  ) => {
    mocks.request = request;
    mocks.enabled = options;
    return {
      ...mocks.state,
      error: null,
      get data() {
        mocks.reads++;
        return mocks.data;
      },
    };
  },
}));
vi.mock('@app/features/next-soup/queries/embedded-search', () => ({
  searchBase: () => ({}),
}));
vi.mock('@app/features/next-soup/queries/search-request', () => ({
  buildSoupSearchRequest: (_state: unknown, search: { query: string }) => ({
    params: { page_size: 100 },
    body: { search_on: 'name_content', query: search.query },
  }),
}));

afterEach(() => {
  mocks.serviceOn = true;
  mocks.reads = 0;
  mocks.state = { isPending: true, isFetching: true, isPlaceholderData: false };
  mocks.data = undefined;
});

function source(text: string, types?: readonly string[]) {
  return createRoot((dispose) => ({
    dispose,
    source: useCommandServiceSearch(
      () => text,
      () => true,
      () => types
    ),
  }));
}

describe('useCommandServiceSearch', () => {
  it('reads no rows from a pending query, whose data would suspend', () => {
    const { source: search, dispose } = source('scope');
    expect(search.items()).toEqual([]);
    expect(search.isLoading()).toBe(true);
    expect(mocks.reads).toBe(0);
    dispose();
  });

  it('asks nothing, and loads nothing, for text it cannot search or with the service off', () => {
    const quotes = source('""');
    expect(quotes.source.isAsking()).toBe(false);
    expect(quotes.source.isLoading()).toBe(false);
    expect(mocks.enabled?.().enabled).toBe(false);
    quotes.dispose();
    mocks.serviceOn = false;
    const off = source('scope');
    expect(off.source.isAsking()).toBe(false);
    expect(off.source.isLoading()).toBe(false);
    off.dispose();
  });

  it('narrows the request to the picked kinds before its limit, matching names', () => {
    const { dispose } = source('scope', ['doc', 'folder']);
    expect(mocks.request?.().body).toMatchObject({
      query: 'type:doc type:folder scope',
      search_on: 'name',
    });
    dispose();
  });
});

const base = { ownerId: 'owner', name: 'Launch plan' };

describe('serviceResultItem', () => {
  it('lists each result under the bucket Quick Access lists it in', () => {
    const cases: [EntityData, string | undefined][] = [
      [
        { ...base, id: 'c1', type: 'channel', channelType: 'public' },
        'channel',
      ],
      [
        { ...base, id: 'c2', type: 'channel', channelType: 'direct_message' },
        'dm',
      ],
      [
        {
          ...base,
          id: 't1',
          type: 'document',
          fileType: 'md',
          subType: { type: 'task' },
        },
        'task',
      ],
      [{ ...base, id: 'n1', type: 'document', fileType: 'md' }, 'note'],
      [{ ...base, id: 'd1', type: 'document', fileType: 'pdf' }, 'document'],
      [{ ...base, id: 'h1', type: 'chat' }, 'chat'],
    ] as [EntityData, string | undefined][];
    for (const [entity, bucket] of cases) {
      expect(serviceResultBucket(entity), entity.id).toBe(bucket);
    }
  });

  it('sorts a result by when it was viewed, else updated, and searches its name', () => {
    const item = serviceResultItem({
      ...base,
      id: 'c1',
      type: 'channel',
      channelType: 'public',
      updatedAt: '2026-12-01T10:00:00Z',
    } as EntityData);
    expect(item).toMatchObject({
      kind: 'entity',
      id: 'c1',
      bucket: 'channel',
      searchText: 'Launch plan',
      sortTimestamp: Date.parse('2026-12-01T10:00:00Z'),
    });
  });

  it('leaves out a kind Cmd+K does not list', () => {
    expect(
      serviceResultItem({
        ...base,
        id: 'm1',
        type: 'channel_message',
      } as EntityData)
    ).toBeUndefined();
  });

  it('lists a result as the entity alone, without the name the service highlighted', () => {
    const entity = {
      ...base,
      id: 'c1',
      type: 'channel',
      channelType: 'public',
    } as EntityData;
    const result: WithSearch<EntityData> = {
      ...entity,
      search: {
        nameHighlight: '<macro_em>Launch</macro_em> plan',
        senderHighlightTerms: null,
        contentHitData: null,
        source: 'service',
      },
    };
    const item = serviceResultItem(result);
    expect(item?.data).toEqual(entity);
    expect(item && isSearchEntity(item.data)).toBe(false);
  });
});
