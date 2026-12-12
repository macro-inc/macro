import { createRoot, createSignal } from 'solid-js';
import { createStore } from 'solid-js/store';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';

const track = vi.hoisted(() => vi.fn());
vi.mock('@app/lib/analytics', () => ({ analytics: { track } }));

const [query, setQuery] = createStore({
  isSuccess: false,
  isPlaceholderData: false,
  isFetching: false,
  isFetchingNextPage: false,
  data: [] as { id: string }[],
});
vi.mock('@queries/soup/search', () => ({
  useSearchSoupQuery: () => query,
  validateSearchServiceText: (text: string) =>
    text.replaceAll('"', '').trim().length > 0,
}));

import type { ChannelEntity, EntityData } from '@entity/types/entity';
import { isSearchEntity } from '@entity/types/search';
import type { SoupSearchPoolEntry } from './context';
import { createSearchState, soupSearchMatchType } from './create-search-state';

beforeEach(() => {
  vi.useFakeTimers();
  track.mockReset();
  setQuery({ isSuccess: false, isFetching: false, data: [] });
});
afterEach(() => {
  vi.useRealTimers();
});

function land(count: number) {
  setQuery({
    isSuccess: true,
    isFetching: false,
    data: Array.from({ length: count }, (_, index) => ({ id: `${index}` })),
  });
}

it('reports only the query the user settles on', () => {
  const [text, setText] = createSignal('');
  const dispose = createRoot((dispose) => {
    createSearchState({
      surface: () => 'email',
      text,
      disableLocalSearch: () => true,
      buildRequest: ({ query, matchType }) => ({
        params: {},
        body: { query, match_type: matchType },
      }),
    });
    return dispose;
  });

  setText('inv');
  vi.advanceTimersByTime(300);
  land(3);
  setQuery({ isFetching: true });
  setText('invoice');
  vi.advanceTimersByTime(300);
  land(12);
  vi.advanceTimersByTime(1500);
  // A refetch or a later page of the same query is not another search.
  setQuery({ isFetching: true });
  land(40);
  vi.advanceTimersByTime(1500);
  dispose();

  expect(track).toHaveBeenCalledExactlyOnceWith('search_performed', {
    surface: 'email',
    matchType: 'partial',
    resultCount: '10-49',
  });
});

it('reports a pending search when the surface closes', () => {
  const dispose = createRoot((dispose) => {
    createSearchState({
      surface: () => 'drive',
      text: () => '"roadmap"',
      disableLocalSearch: () => true,
      buildRequest: ({ query, matchType }) => ({
        params: {},
        body: { query, match_type: matchType },
      }),
    });
    return dispose;
  });
  land(0);
  expect(track).not.toHaveBeenCalled();
  dispose();
  expect(track).toHaveBeenCalledExactlyOnceWith('search_performed', {
    surface: 'drive',
    matchType: 'exact',
    resultCount: '0',
  });
});

it('counts the same query again after the box is cleared', () => {
  const [text, setText] = createSignal('');
  const dispose = createRoot((dispose) => {
    createSearchState({
      surface: () => 'search',
      text,
      disableLocalSearch: () => true,
      buildRequest: ({ query, matchType }) => ({
        params: {},
        body: { query, match_type: matchType },
      }),
    });
    return dispose;
  });

  setText('invoice');
  vi.advanceTimersByTime(300);
  land(3);
  vi.advanceTimersByTime(1500);
  setText('');
  vi.advanceTimersByTime(300);
  setText('invoice');
  vi.advanceTimersByTime(300);
  land(3);
  vi.advanceTimersByTime(1500);
  dispose();

  expect(track).toHaveBeenCalledTimes(2);
});

it('searches for one quoted phrase exactly, in straight or curly quotes', () => {
  for (const query of ['"team lunch"', '“team lunch”', '„team lunch“']) {
    expect(soupSearchMatchType(query)).toBe('exact');
  }
  for (const query of ['team lunch', '“team lunch” menu', '“team” “lunch”']) {
    expect(soupSearchMatchType(query)).toBe('partial');
  }
});

it('settles once the name text does, when operators leave it empty', () => {
  const [text, setText] = createSignal('');
  const [nameText, setNameText] = createSignal('');
  const { state, dispose } = createRoot((dispose) => ({
    state: createSearchState({
      surface: () => 'search',
      text,
      nameText,
      disableLocalSearch: () => true,
      buildRequest: ({ query, matchType }) => ({
        params: {},
        body: { query, match_type: matchType },
      }),
    }),
    dispose,
  }));

  setText('budget');
  setNameText('budget');
  vi.advanceTimersByTime(300);
  expect(state.isLocalSearchSettling()).toBe(false);

  // `tag:work` narrows past name matches, so the name text empties.
  setText('budget tag:work');
  setNameText('');
  vi.advanceTimersByTime(300);
  expect(state.isLocalSearchSettling()).toBe(false);
  dispose();
});

it('keeps the last results while the next search waits and loads, only where asked', () => {
  for (const keep of [false, true]) {
    setQuery({ isSuccess: false, isFetching: false, data: [] });
    const [text, setText] = createSignal('');
    let state: ReturnType<typeof createSearchState> | undefined;
    const dispose = createRoot((dispose) => {
      state = createSearchState({
        surface: () => 'search',
        text,
        disableLocalSearch: () => true,
        keepRowsWhileSearching: () => keep,
        buildRequest: ({ query, matchType }) => ({
          params: {},
          body: { query, match_type: matchType },
        }),
      });
      return dispose;
    });
    const shown = () => state?.data().map((entity) => entity.id) ?? [];

    setText('birds');
    vi.advanceTimersByTime(300);
    land(3);
    expect(shown()).toEqual(['0', '1', '2']);

    // Typed on: the next search waits out its debounce, then loads.
    setText('birds folder');
    vi.advanceTimersByTime(50);
    expect(shown()).toEqual(keep ? ['0', '1', '2'] : []);
    vi.advanceTimersByTime(250);
    setQuery({ isFetching: true, isPlaceholderData: true });
    expect(shown()).toEqual(keep ? ['0', '1', '2'] : []);

    setQuery({ isPlaceholderData: false });
    land(2);
    expect(shown()).toEqual(['0', '1']);
    dispose();
  }
});

it('keeps the rows a search has through its refetch, and one that fails, only where asked', () => {
  for (const keep of [false, true]) {
    setQuery({ isSuccess: false, isFetching: false, data: [] });
    const [text, setText] = createSignal('');
    let state: ReturnType<typeof createSearchState> | undefined;
    const dispose = createRoot((dispose) => {
      state = createSearchState({
        surface: () => 'search',
        text,
        disableLocalSearch: () => true,
        keepRowsWhileSearching: () => keep,
        buildRequest: ({ query, matchType }) => ({
          params: {},
          body: { query, match_type: matchType },
        }),
      });
      return dispose;
    });
    const shown = () => state?.data().map((entity) => entity.id) ?? [];

    setText('birds');
    vi.advanceTimersByTime(300);
    land(2);
    setQuery({ isFetching: true });
    expect(shown()).toEqual(keep ? ['0', '1'] : []);
    setQuery({ isFetching: false, isSuccess: false });
    expect(shown()).toEqual(keep ? ['0', '1'] : []);
    dispose();
  }
});

it('drops the kept rows once the field is cleared, though the next query is typed within the debounce', () => {
  setQuery({ isSuccess: false, isFetching: false, data: [] });
  const [text, setText] = createSignal('');
  let state: ReturnType<typeof createSearchState> | undefined;
  const dispose = createRoot((dispose) => {
    state = createSearchState({
      surface: () => 'search',
      text,
      disableLocalSearch: () => true,
      keepRowsWhileSearching: () => true,
      buildRequest: ({ query, matchType }) => ({
        params: {},
        body: { query, match_type: matchType },
      }),
    });
    return dispose;
  });
  const shown = () => state?.data().map((entity) => entity.id) ?? [];

  setText('birds');
  vi.advanceTimersByTime(300);
  land(3);
  expect(shown()).toEqual(['0', '1', '2']);

  setText('');
  vi.advanceTimersByTime(100);
  setText('invoices');
  vi.advanceTimersByTime(50);
  expect(shown()).toEqual([]);
  dispose();
});

it("lists channels a member's address finds, naming it beside a name that doesn't show the person", () => {
  const viewer = 'macro|viewer@example.com';
  const ana = 'macro|ana@example.com';
  const channel = (
    id: string,
    name: string,
    channelType: ChannelEntity['channelType'],
    participantIds: string[]
  ): SoupSearchPoolEntry => ({
    data: {
      type: 'channel',
      id,
      name,
      ownerId: viewer,
      channelType,
      participantIds,
    },
  });
  const pool = [
    channel('launch', 'Launch', 'public', [viewer, ana]),
    channel('dm', 'Ana Lima', 'direct_message', [viewer, ana]),
    channel('group', 'Ana Lima, Bo Chen', 'private', [viewer, ana]),
    channel('secret', 'Secret', 'private', [ana, 'macro|outsider@example.com']),
  ];
  const [text, setText] = createSignal('');
  const { state, dispose } = createRoot((dispose) => ({
    state: createSearchState({
      surface: () => 'search',
      text,
      localPool: () => pool,
      viewerId: () => viewer,
      buildRequest: ({ query, matchType }) => ({
        params: {},
        body: { query, match_type: matchType },
      }),
    }),
    dispose,
  }));

  const shownFor = (query: string) => {
    setText(query);
    vi.advanceTimersByTime(50);
    return new Map(
      state
        .data()
        .map((entity) => [
          entity.id,
          isSearchEntity(entity) ? entity.search.matchedMember : 'none',
        ])
    );
  };
  const byAddress = shownFor('ana@exa');
  // The name already shows why Launch matched.
  const byNameAndAddress = shownFor('launch ana@');
  dispose();

  expect(byAddress).toEqual(
    new Map([
      ['launch', 'ana@example.com'],
      ['dm', undefined],
      ['group', undefined],
    ])
  );
  expect(byNameAndAddress.get('launch')).toBe(undefined);
  expect(byNameAndAddress.has('launch')).toBe(true);
});

it("names a member's address on the name and service rows Search lists, not only on the merged ones", () => {
  const viewer = 'macro|viewer@example.com';
  const ana = 'macro|ana@example.com';
  const launch: ChannelEntity = {
    type: 'channel',
    id: 'launch',
    name: 'Launch',
    ownerId: viewer,
    channelType: 'public',
    participantIds: [viewer, ana],
  };
  const roadmap: ChannelEntity = { ...launch, id: 'roadmap', name: 'Roadmap' };
  // The service sends a channel without its members.
  const { participantIds: _, ...roadmapFound } = roadmap;
  const roadmapFromService = {
    ...roadmapFound,
    search: {
      nameHighlight: null,
      senderHighlightTerms: null,
      contentHitData: null,
      source: 'service' as const,
    },
  };
  const [text, setText] = createSignal('');
  const { state, dispose } = createRoot((dispose) => ({
    state: createSearchState({
      surface: () => 'search',
      text,
      localPool: () => [{ data: launch }, { data: roadmap }],
      viewerId: () => viewer,
      buildRequest: ({ query, matchType }) => ({
        params: {},
        body: { query, match_type: matchType },
      }),
    }),
    dispose,
  }));
  const addresses = (entities: EntityData[]) =>
    new Map(
      entities.map((entity) => [
        entity.id,
        isSearchEntity(entity) ? entity.search.matchedMember : 'none',
      ])
    );

  setText('ana@example');
  vi.advanceTimersByTime(300);
  setQuery({ isSuccess: true, isFetching: false, data: [roadmapFromService] });
  const local = addresses(state.localFuzzyResults());
  const service = addresses(state.serviceSearchResults());
  dispose();

  expect(local).toEqual(
    new Map([
      ['launch', 'ana@example.com'],
      ['roadmap', 'ana@example.com'],
    ])
  );
  expect(service).toEqual(new Map([['roadmap', 'ana@example.com']]));
});

const POOL_VIEWER = 'macro|viewer@example.com';

const poolChannel = (
  id: string,
  name: string,
  channelType: ChannelEntity['channelType'] = 'private'
): SoupSearchPoolEntry => ({
  data: {
    type: 'channel',
    id,
    name,
    ownerId: POOL_VIEWER,
    channelType,
    participantIds: [POOL_VIEWER],
  },
});

function searchPool(pool: SoupSearchPoolEntry[], search: string) {
  const [text, setText] = createSignal('');
  const { state, dispose } = createRoot((dispose) => ({
    state: createSearchState({
      surface: () => 'search',
      text,
      localPool: () => pool,
      viewerId: () => POOL_VIEWER,
      buildRequest: ({ query, matchType }) => ({
        params: {},
        body: { query, match_type: matchType },
      }),
    }),
    dispose,
  }));
  setText(search);
  vi.advanceTimersByTime(50);
  const listed = state.localFuzzyResults().map((entity) => entity.id);
  const channelMatchIds = state.localChannelMatchIds();
  dispose();
  return { listed, channelMatchIds };
}

it.each([250, 500])(
  'lists one page of the %i channels a one-letter name search matches, keeping its best matches',
  (count) => {
    const pool = [
      ...Array.from({ length: count }, (_, index) =>
        poolChannel(`group-${index}`, `Group ${index}`)
      ),
      poolChannel('updates', 'Updates'),
    ];

    const { listed, channelMatchIds } = searchPool(pool, 'u');

    // The ranking scores every name match alike and keeps the pool's order, so
    // only how well its name matches keeps the last channel.
    expect(listed).toEqual([
      ...Array.from({ length: 99 }, (_, index) => `group-${index}`),
      'updates',
    ]);
    expect(channelMatchIds).toHaveLength(count + 1);
  }
);

it('keeps a DM whose person matches among the channels it lists', () => {
  const pool = [
    ...Array.from({ length: 150 }, (_, index) =>
      poolChannel(`mobile-${index}`, `Mobile team ${index}`)
    ),
    poolChannel('dm-bob', 'Bob Miller', 'direct_message'),
  ];

  expect(searchPool(pool, 'm').listed).toContain('dm-bob');
});

it('keeps a channel before group chats whose names match as well', () => {
  const pool = [
    ...Array.from({ length: 120 }, (_, index) =>
      poolChannel(`chat-${index}`, `Mia ${index}, Bob ${index}`)
    ),
    poolChannel('marketing', 'Marketing'),
  ];

  expect(searchPool(pool, 'm').listed).toContain('marketing');
});

it('matches typed words in the local pool as unbroken runs only where asked', () => {
  const channel = (id: string, name: string): SoupSearchPoolEntry => ({
    data: {
      type: 'channel',
      id,
      name,
      ownerId: 'macro|viewer@example.com',
      channelType: 'public',
      participantIds: [],
    },
  });
  const pool = [
    channel('campus', 'Macro Support x campus events'),
    channel('acme', 'Acme renewal'),
    channel('paper', 'Macro Support x cold paper'),
  ];
  const channelMatches = (query: string, unbrokenTermsOnly: boolean) => {
    const { state, dispose } = createRoot((dispose) => ({
      state: createSearchState({
        surface: () => 'search',
        text: () => query,
        localPool: () => pool,
        unbrokenTermsOnly: () => unbrokenTermsOnly,
        buildRequest: ({ query, matchType }) => ({
          params: {},
          body: { query, match_type: matchType },
        }),
      }),
      dispose,
    }));
    vi.advanceTimersByTime(50);
    const ids = state.localChannelMatchIds();
    dispose();
    return ids;
  };

  expect(channelMatches('acme', true)).toEqual(['acme']);
  expect(channelMatches('copper', true)).toEqual([]);
  expect(channelMatches('acme', false)).toEqual(['campus', 'acme']);
  expect(channelMatches('copper', false)).toEqual(['paper']);
});

it('lists a channel its customer finds, naming the customer by name, or by address on a row without the list', () => {
  const viewer = 'macro|viewer@example.com';
  const support: ChannelEntity = {
    type: 'channel',
    id: 'support',
    name: 'Support x north',
    ownerId: viewer,
    channelType: 'private',
    participantIds: [viewer, 'macro|ana@copper.example'],
    outsideMembers: [
      {
        name: 'Ana Customer',
        email: 'ana@copper.example',
        domain: 'copper.example',
      },
    ],
  };
  // Synced before the server listed outside members.
  const older: ChannelEntity = {
    type: 'channel',
    id: 'older',
    name: 'Old support',
    ownerId: viewer,
    channelType: 'private',
    participantIds: [viewer, 'macro|ivo@north.example'],
  };
  const fromService = (entity: ChannelEntity) => {
    const { participantIds: _, outsideMembers: __, ...found } = entity;
    return {
      ...found,
      search: {
        nameHighlight: null,
        senderHighlightTerms: null,
        contentHitData: null,
        source: 'service' as const,
      },
    };
  };
  const [text, setText] = createSignal('');
  const { state, dispose } = createRoot((dispose) => ({
    state: createSearchState({
      surface: () => 'search',
      text,
      localPool: () => [{ data: support }, { data: older }],
      viewerId: () => viewer,
      unbrokenTermsOnly: () => true,
      buildRequest: ({ query, matchType }) => ({
        params: {},
        body: { query, match_type: matchType },
      }),
    }),
    dispose,
  }));
  const members = (entities: EntityData[]) =>
    new Map(
      entities.map((entity) => [
        entity.id,
        isSearchEntity(entity) ? entity.search.matchedMember : 'none',
      ])
    );

  setText('customer');
  vi.advanceTimersByTime(300);
  setQuery({
    isSuccess: true,
    isFetching: false,
    data: [fromService(support)],
  });
  const local = members(state.localFuzzyResults());
  const service = members(state.serviceSearchResults());
  setText('ivo');
  vi.advanceTimersByTime(300);
  setQuery({ isSuccess: true, isFetching: false, data: [fromService(older)] });
  const fallback = members(state.serviceSearchResults());
  const olderLocally = members(state.localFuzzyResults());
  dispose();

  expect(local).toEqual(new Map([['support', 'Ana Customer']]));
  expect(service).toEqual(new Map([['support', 'Ana Customer']]));
  expect(fallback).toEqual(new Map([['older', 'ivo@north.example']]));
  // Only the server's list finds a channel on the device.
  expect(olderLocally.has('older')).toBe(false);
});

it("names the customer beside a channel the service found by their name, from the device's record when the pool has no list for it", async () => {
  const viewer = 'macro|viewer@example.com';
  const ana = {
    name: 'Ana Customer',
    email: 'ana@copper.example',
    domain: 'copper.example',
  };
  const pooled: ChannelEntity = {
    type: 'channel',
    id: 'pooled',
    name: 'Support x south',
    ownerId: viewer,
    channelType: 'private',
    participantIds: [viewer, 'macro|ana@copper.example'],
    outsideMembers: [ana],
  };
  const fromService = (id: string, name: string) => ({
    type: 'channel' as const,
    id,
    name,
    ownerId: viewer,
    channelType: 'private' as const,
    search: {
      nameHighlight: null,
      senderHighlightTerms: null,
      contentHitData: null,
      source: 'service' as const,
    },
  });
  // A directory row: its participants, without the server's list.
  const northFromDirectory: ChannelEntity = {
    type: 'channel',
    id: 'north',
    name: 'Support x north',
    ownerId: viewer,
    channelType: 'private',
    participantIds: [viewer, 'macro|ana@copper.example'],
  };
  // The device holds the list for the channels the pool has none for, but
  // one synced before the server sent it.
  const read = vi.fn(async (channelIds: readonly string[]) => {
    await Promise.resolve();
    return new Map(
      channelIds.flatMap((id) =>
        id === 'north' || id === 'east' ? [[id, [ana]] as const] : []
      )
    );
  });
  const [text, setText] = createSignal('');
  const { state, dispose } = createRoot((dispose) => ({
    state: createSearchState({
      surface: () => 'search',
      text,
      localPool: () => [{ data: pooled }, { data: northFromDirectory }],
      viewerId: () => viewer,
      unbrokenTermsOnly: () => true,
      readChannelOutsideMembers: read,
      buildRequest: ({ query, matchType }) => ({
        params: {},
        body: { query, match_type: matchType },
      }),
    }),
    dispose,
  }));
  const members = (entities: EntityData[]) =>
    new Map(
      entities.map((entity) => [
        entity.id,
        isSearchEntity(entity) ? entity.search.matchedMember : 'none',
      ])
    );

  setText('customer');
  vi.advanceTimersByTime(300);
  setQuery({
    isSuccess: true,
    isFetching: false,
    data: [
      fromService('north', 'Support x north'),
      fromService('pooled', 'Support x south'),
      fromService('older', 'Old support'),
    ],
  });
  await vi.waitFor(() =>
    expect(members(state.serviceSearchResults())).toEqual(
      new Map([
        ['north', 'Ana Customer'],
        ['pooled', 'Ana Customer'],
        ['older', undefined],
      ])
    )
  );
  setText('ana customer');
  vi.advanceTimersByTime(300);
  setQuery({
    isSuccess: true,
    isFetching: false,
    data: [
      fromService('north', 'Support x north'),
      fromService('east', 'Support x east'),
    ],
  });
  await vi.waitFor(() =>
    expect(members(state.serviceSearchResults()).get('east')).toBe(
      'Ana Customer'
    )
  );
  dispose();

  // Only channels the pool has no list for are read, each once.
  expect(read.mock.calls).toEqual([[['north', 'older']], [['east']]]);
});

it.each([2_000, 4_000])(
  "reads the members of only the service's channels the pool doesn't list, with %i pooled",
  async (pooledCount) => {
    const viewer = 'macro|viewer@example.com';
    const channel = (id: string): ChannelEntity => ({
      type: 'channel',
      id,
      name: `Support ${id}`,
      ownerId: viewer,
      channelType: 'private',
      participantIds: [viewer],
      outsideMembers: [],
    });
    const pool = Array.from({ length: pooledCount }, (_, index) => ({
      data: channel(`pooled-${index}`),
    }));
    const page = Array.from({ length: 50 }, (_unused, index) => {
      const {
        participantIds: _,
        outsideMembers: __,
        ...found
      } = channel(index % 2 ? `pooled-${index}` : `unpooled-${index}`);
      return {
        ...found,
        search: {
          nameHighlight: null,
          senderHighlightTerms: null,
          contentHitData: null,
          source: 'service' as const,
        },
      };
    });
    const read = vi.fn(async (_channelIds: readonly string[]) => new Map());
    const [text, setText] = createSignal('');
    const dispose = createRoot((dispose) => {
      createSearchState({
        surface: () => 'search',
        text,
        localPool: () => pool,
        viewerId: () => viewer,
        readChannelOutsideMembers: read,
        buildRequest: ({ query, matchType }) => ({
          params: {},
          body: { query, match_type: matchType },
        }),
      });
      return dispose;
    });

    setText('support');
    vi.advanceTimersByTime(300);
    setQuery({ isSuccess: true, isFetching: false, data: page });
    await vi.advanceTimersByTimeAsync(0);
    dispose();

    expect(read).toHaveBeenCalledOnce();
    expect(read.mock.calls[0][0]).toHaveLength(25);
  }
);

it('asks again for channels whose read failed or came before the device had a cache', async () => {
  const viewer = 'macro|viewer@example.com';
  const fromService = (id: string) => ({
    type: 'channel' as const,
    id,
    name: `Support ${id}`,
    ownerId: viewer,
    channelType: 'private' as const,
    search: {
      nameHighlight: null,
      senderHighlightTerms: null,
      contentHitData: null,
      source: 'service' as const,
    },
  });
  const answers = [
    () => Promise.reject<undefined>(new Error('read failed')),
    () => Promise.resolve(undefined),
    () => Promise.resolve(new Map<string, never[]>()),
  ];
  const read = vi.fn(
    (_channelIds: readonly string[]) =>
      answers.shift()?.() ?? Promise.resolve(undefined)
  );
  const [text, setText] = createSignal('');
  const dispose = createRoot((dispose) => {
    createSearchState({
      surface: () => 'search',
      text,
      viewerId: () => viewer,
      // As the Search view does, so rows don't drop between searches.
      keepRowsWhileSearching: () => true,
      readChannelOutsideMembers: read,
      buildRequest: ({ query, matchType }) => ({
        params: {},
        body: { query, match_type: matchType },
      }),
    });
    return dispose;
  });
  const land = async (query: string, ids: string[]) => {
    setText(query);
    vi.advanceTimersByTime(300);
    setQuery({
      isSuccess: true,
      isFetching: false,
      data: ids.map(fromService),
    });
    await vi.advanceTimersByTimeAsync(0);
  };

  await land('ana', ['north']);
  await land('ana c', ['north', 'east']);
  await land('ana cu', ['north', 'east', 'west']);
  await land('ana cus', ['north', 'east', 'west', 'south']);
  dispose();

  expect(read.mock.calls).toEqual([
    [['north']],
    [['north', 'east']],
    [['north', 'east', 'west']],
    [['south']],
  ]);
});

it("names the member a service channel was found by with local search off, as the phone's search runs", async () => {
  const viewer = 'macro|viewer@example.com';
  const ana = {
    name: 'Ana Customer',
    email: 'ana@copper.example',
    domain: 'copper.example',
  };
  const fromDirectory: ChannelEntity = {
    type: 'channel',
    id: 'north',
    name: 'Support x north',
    ownerId: viewer,
    channelType: 'private',
    participantIds: [viewer, 'macro|ana@copper.example'],
  };
  const { participantIds: _, ...found } = fromDirectory;
  const fromService = {
    ...found,
    search: {
      nameHighlight: null,
      senderHighlightTerms: null,
      contentHitData: null,
      source: 'service' as const,
    },
  };
  const [text, setText] = createSignal('');
  const { state, dispose } = createRoot((dispose) => ({
    state: createSearchState({
      surface: () => 'mobile_search',
      text,
      disableLocalSearch: () => true,
      localPool: () => [{ data: fromDirectory }],
      viewerId: () => viewer,
      readChannelOutsideMembers: async () => new Map([['north', [ana]]]),
      buildRequest: ({ query, matchType }) => ({
        params: {},
        body: { query, match_type: matchType },
      }),
    }),
    dispose,
  }));
  const shown = () => {
    const [row] = state.data();
    return row && isSearchEntity(row) ? row.search.matchedMember : undefined;
  };

  setText('ana@copper');
  vi.advanceTimersByTime(300);
  setQuery({ isSuccess: true, isFetching: false, data: [fromService] });
  const byAddress = shown();
  setText('customer');
  vi.advanceTimersByTime(300);
  setQuery({ isSuccess: true, isFetching: false, data: [{ ...fromService }] });
  await vi.waitFor(() => expect(shown()).toBe('Ana Customer'));
  dispose();

  expect(byAddress).toBe('ana@copper.example');
});
