import { MAX_PAGES_PER_LOAD } from '@app/features/email-view/queries/advance-empty-pages';
import { ThrownResultError } from '@core/util/result';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { PropertyDefinitionResponse } from '@service-properties/generated/schemas/propertyDefinitionResponse';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { searchFiltersSchema } from '../core/search-filters';
import { NO_SEARCH_OPERATOR_NAMES } from '../core/search-operator-filters';
import { compileSearchQuery, SEARCH_INDEX_SEEDS } from '../core/search-query';
import { SoupViewContextProvider, useSoupView } from './soup-view-context';

// The provider builds its query options during setup. solid-query evaluates an
// options accessor synchronously inside the hook call (createMemo), so anything
// the accessor reads must already be declared. These mocks keep that eager
// evaluation while stubbing the network-backed queries.
const mocks = vi.hoisted(() => {
  // jsdom's WebSocket delegates to `ws`, which refuses to run in a browser
  // environment; app-shell singletons open one at import time.
  class FakeWebSocket {
    readyState = 1;
    close() {}
    send() {}
    addEventListener() {}
    removeEventListener() {}
  }
  vi.stubGlobal('WebSocket', FakeWebSocket);
  return {
    itemsOptionsEvaluated: vi.fn(),
    groupedOptionsEvaluated: vi.fn(),
    searchOptionsEvaluated: vi.fn(),
    itemsInput: undefined as (() => unknown) | undefined,
    // The request the view builds for the search service.
    searchInput: undefined as (() => unknown) | undefined,
    view: 'home',
    typedSearch: true,
    typedSearchAccessor: undefined as (() => boolean) | undefined,
    serviceRows: undefined as unknown[] | undefined,
    statusDefinitions: undefined as
      | (() => PropertyDefinitionResponse[])
      | undefined,
    // What the view lists itself by name, as the local entity pool.
    localPool: [] as { data: unknown }[],
    // The service query's state: showing the last search's rows as a
    // placeholder, and fetching.
    setServiceState: undefined as
      | ((state: { placeholder: boolean; fetching: boolean }) => void)
      | undefined,
    serviceError: null as unknown,
    // Pages the view's own list or the service hands out: the first at
    // once, then one per next-page read.
    feedPages: undefined as unknown[][] | undefined,
    servicePages: undefined as unknown[][] | undefined,
    pageReads: 0,
    // Pages by the query text sent, as the service answers each search.
    pagesByQuery: undefined as Record<string, unknown[][]> | undefined,
    // Drops rows from what the service lists, as a deletion does.
    setDropped: undefined as ((ids: string[]) => void) | undefined,
    // The next-page read, counted from 1, that fails once.
    failRead: undefined as number | undefined,
  };
});

vi.mock('@queries/soup/items', async () => {
  const { createSignal } = await import('solid-js');
  return {
    useSoupItemsQuery: (
      input: () => unknown,
      options?: () => { meta?: unknown }
    ) => {
      input();
      const evaluated = options?.();
      // The view's own list is the one that resets its groups on refresh.
      const ownList = !!evaluated && 'onBeforeGraphqlRefresh' in evaluated;
      if (ownList) {
        mocks.itemsInput = input;
      }
      mocks.itemsOptionsEvaluated(evaluated);
      const pages = ownList ? mocks.feedPages : undefined;
      if (pages) {
        const [loaded, setLoaded] = createSignal(1);
        return {
          get data() {
            return { entities: pages.slice(0, loaded()).flat() };
          },
          error: null,
          isLoading: false,
          isFetching: false,
          isFetchingNextPage: false,
          isPlaceholderData: false,
          isEnabled: true,
          get hasNextPage() {
            return loaded() < pages.length;
          },
          fetchNextPage: async () => {
            mocks.pageReads++;
            setLoaded((count) => count + 1);
          },
          refresh: vi.fn(),
          resetToInitialPage: vi.fn(),
        };
      }
      return {
        data: undefined,
        error: null,
        isLoading: false,
        isFetching: false,
        isFetchingNextPage: false,
        isPlaceholderData: false,
        isEnabled: () => true,
        hasNextPage: false,
        fetchNextPage: vi.fn(),
        refresh: vi.fn(),
        resetToInitialPage: vi.fn(),
      };
    },
  };
});

vi.mock('@queries/soup/grouped/create-grouped-soup-queries', () => ({
  createGroupedSoupQueries: (args: {
    initialPage: () => unknown;
    queryOptions: () => { meta?: unknown };
  }) => {
    args.initialPage();
    mocks.groupedOptionsEvaluated(args.queryOptions());
    return { map: () => new Map(), resetToInitialPage: vi.fn() };
  },
}));

vi.mock('@queries/soup/search', async () => {
  const { createSignal } = await import('solid-js');
  const [state, setState] = createSignal({
    placeholder: false,
    fetching: false,
  });
  mocks.setServiceState = setState;
  return {
    validateSearchServiceText: () =>
      mocks.serviceRows !== undefined ||
      mocks.servicePages !== undefined ||
      mocks.pagesByQuery !== undefined,
    useSearchSoupQuery: (input: () => unknown, options?: () => unknown) => {
      input();
      mocks.searchInput = input;
      mocks.searchOptionsEvaluated(options?.());
      const byQuery = mocks.pagesByQuery;
      if (byQuery) {
        const [loaded, setLoaded] = createSignal<Record<string, number>>({});
        const [fetchingNext, setFetchingNext] = createSignal(false);
        const [dropped, setDropped] = createSignal<string[]>([]);
        mocks.setDropped = setDropped;
        const query = () =>
          (input() as { body?: { query?: string } }).body?.query ?? '';
        const pagesOf = () => byQuery[query()] ?? [[]];
        return {
          get data() {
            return pagesOf()
              .slice(0, loaded()[query()] ?? 1)
              .flat()
              .filter((row) => !dropped().includes((row as { id: string }).id));
          },
          isSuccess: true,
          isError: false,
          isFetchNextPageError: false,
          get isPlaceholderData() {
            return state().placeholder;
          },
          error: null,
          isLoading: false,
          get isFetching() {
            return state().fetching;
          },
          get isFetchingNextPage() {
            return fetchingNext();
          },
          isEnabled: true,
          get hasNextPage() {
            return (loaded()[query()] ?? 1) < pagesOf().length;
          },
          fetchNextPage: async () => {
            mocks.pageReads++;
            const key = query();
            setFetchingNext(true);
            await new Promise((resolve) => setTimeout(resolve, 200));
            setLoaded((counts) => ({
              ...counts,
              [key]: (counts[key] ?? 1) + 1,
            }));
            setFetchingNext(false);
          },
        };
      }
      const pages = mocks.servicePages;
      if (pages) {
        const [loaded, setLoaded] = createSignal(1);
        const [failed, setFailed] = createSignal(false);
        return {
          get data() {
            return pages.slice(0, loaded()).flat();
          },
          get isSuccess() {
            return !failed();
          },
          get isError() {
            return failed();
          },
          get isFetchNextPageError() {
            return failed();
          },
          isPlaceholderData: false,
          error: null,
          isLoading: false,
          isFetching: false,
          isFetchingNextPage: false,
          isEnabled: true,
          get hasNextPage() {
            return loaded() < pages.length;
          },
          fetchNextPage: async () => {
            mocks.pageReads++;
            const fails = mocks.pageReads === mocks.failRead;
            setFailed(fails);
            if (!fails) setLoaded((count) => count + 1);
          },
        };
      }
      return {
        get data() {
          return mocks.serviceRows;
        },
        get isSuccess() {
          return mocks.serviceRows !== undefined;
        },
        get isPlaceholderData() {
          return state().placeholder;
        },
        get error() {
          return mocks.serviceError;
        },
        isLoading: false,
        get isFetching() {
          return state().fetching;
        },
        isFetchingNextPage: false,
        hasNextPage: false,
        fetchNextPage: vi.fn(),
      };
    },
  };
});
vi.mock('@app/features/soup/search', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  useSearchContext: () => ({
    entityPool: () => () => mocks.localPool,
    routinePool: () => [],
  }),
  useOptionalSearchContext: () => ({
    entityPool: () => () => [],
    routinePool: () => [],
  }),
}));
vi.mock('@queries/properties/tags', () => ({
  useTagsQuery: () => ({ data: [], isSuccess: true }),
}));
vi.mock('@queries/properties/definitions', () => ({
  useListPropertiesQuery: () => ({
    get data() {
      return mocks.statusDefinitions?.() ?? [];
    },
    isSuccess: true,
  }),
}));
vi.mock('@service-connection/websocket', () => ({
  ws: { send() {}, addEventListener() {}, removeEventListener() {} },
  state: () => 'closed',
  createConnectionBlockWebsocketEffect() {},
  createConnectionWebsocketEffect() {},
  parseWebsocketPayload: () => undefined,
}));
vi.mock('@components/app/split-layout/layoutUtils', () => ({
  useSplitPanelOrThrow: () => ({
    handle: {
      id: 'panel-1',
      isActive: () => true,
      content: () => ({ type: 'component', id: mocks.view }),
      currentEntryState: () => undefined,
      registerEntryStateCaptor: () => () => {},
    },
  }),
}));
vi.mock('@core/context/user', () => ({ useUserId: () => () => 'user-1' }));
vi.mock('@components/app/GlobalAppState', () => ({
  useGlobalNotificationSource: () => ({}),
}));
vi.mock('@queries/team/teams', () => ({ useIsTeamAdmin: () => () => false }));
vi.mock('@app/features/next-soup/use-soup-filter-persistence', () => ({
  useSoupFilterPersistence: () => [vi.fn()],
}));
vi.mock('@app/lib/analytics/posthog', () => ({
  useFeatureFlag: (flag: { key: string }) => () => ({
    enabled:
      flag.key === 'enable-search-operators' &&
      (mocks.typedSearchAccessor?.() ?? mocks.typedSearch),
  }),
}));

afterEach(() => {
  cleanup();
  vi.clearAllMocks();
  mocks.view = 'home';
  mocks.typedSearch = true;
  mocks.typedSearchAccessor = undefined;
  mocks.serviceRows = undefined;
  mocks.statusDefinitions = undefined;
  mocks.localPool = [];
  mocks.setServiceState?.({ placeholder: false, fetching: false });
  mocks.serviceError = null;
  mocks.feedPages = undefined;
  mocks.servicePages = undefined;
  mocks.pageReads = 0;
  mocks.pagesByQuery = undefined;
  mocks.setDropped = undefined;
  mocks.failRead = undefined;
  vi.useRealTimers();
});

function mountSearchView() {
  mocks.view = 'search';
  const client = new QueryClient({
    defaultOptions: { queries: { retry: false } },
  });
  let view: ReturnType<typeof useSoupView> | undefined;
  const Probe = () => {
    view = useSoupView();
    return null;
  };
  render(() => (
    <QueryClientProvider client={client}>
      <SoupViewContextProvider>
        <Probe />
      </SoupViewContextProvider>
    </QueryClientProvider>
  ));
  if (!view) throw new Error('no soup view');
  return view;
}

it('recompiles category intent when the authorized catalog changes without rewriting saved IDs', () => {
  const firstId = '00000000-0000-0000-0000-000000000071';
  const secondId = '00000000-0000-0000-0000-000000000072';
  const definition: PropertyDefinitionResponse = {
    definition: {
      id: SYSTEM_PROPERTY_IDS.STATUS,
      display_name: 'Status',
      data_type: 'SELECT_STRING',
      is_multi_select: false,
      is_metadata: false,
      is_system: true,
      owner: { scope: 'system' },
      specific_entity_type: null,
      created_at: '2026-01-01T00:00:00Z',
      updated_at: '2026-01-01T00:00:00Z',
    },
    property_options: [
      {
        id: firstId,
        property_definition_id: SYSTEM_PROPERTY_IDS.STATUS,
        display_order: 0,
        value: { type: 'string', value: 'Finished' },
        color: null,
        created_at: '2026-01-01T00:00:00Z',
        updated_at: '2026-01-01T00:00:00Z',
        status_metadata: {
          id: firstId,
          category: 'completed',
          lifecycle: 'active',
          statusVisible: false,
          categoryVisible: true,
          isSelectable: false,
          isBuiltin: false,
        },
      },
    ],
  };
  const [definitions, setDefinitions] = createSignal<
    PropertyDefinitionResponse[]
  >([definition]);
  mocks.statusDefinitions = definitions;
  const view = mountSearchView();
  view.queryFilters.replace({
    taskStatusCategories: { include: ['completed'] },
  });
  expect(JSON.stringify(mocks.itemsInput?.())).toContain(firstId);
  expect(JSON.stringify(mocks.itemsInput?.())).not.toContain(secondId);
  const first = definition.property_options[0];
  setDefinitions([
    {
      ...definition,
      property_options: [
        first,
        {
          ...first,
          id: secondId,
          status_metadata: { ...first.status_metadata!, id: secondId },
        },
      ],
    },
  ]);
  expect(JSON.stringify(mocks.itemsInput?.())).toContain(secondId);
  expect(JSON.stringify(view.queryFilters.state)).not.toContain(firstId);
  setDefinitions([]);
  expect(JSON.stringify(mocks.itemsInput?.())).not.toContain(firstId);
  expect(JSON.stringify(mocks.itemsInput?.())).not.toContain(secondId);
});

describe('SoupViewContextProvider setup', () => {
  it('mounts with query options evaluated synchronously during setup', () => {
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    render(() => (
      <QueryClientProvider client={client}>
        <SoupViewContextProvider>
          <div data-testid="child">ready</div>
        </SoupViewContextProvider>
      </QueryClientProvider>
    ));

    expect(screen.getByTestId('child').textContent).toBe('ready');
    // The list, then the featured rows' two reads: listed, and unfolded chats.
    expect(mocks.itemsOptionsEvaluated).toHaveBeenCalledTimes(3);
    expect(mocks.itemsOptionsEvaluated).toHaveBeenLastCalledWith(
      expect.objectContaining({ enabled: false, graphqlCacheFirstEntities: [] })
    );
    expect(mocks.groupedOptionsEvaluated).toHaveBeenCalledTimes(1);
    expect(mocks.searchOptionsEvaluated).toHaveBeenCalledTimes(1);
    expect(mocks.searchOptionsEvaluated).toHaveBeenCalledWith({
      enabled: false,
    });
    const meta = mocks.itemsOptionsEvaluated.mock.calls[0]?.[0]?.meta as {
      itemFilter?: unknown;
      insertFilter?: unknown;
    };
    expect(typeof meta.itemFilter).toBe('function');
    expect(typeof meta.insertFilter).toBe('function');
  });

  it('awaits input in Search while only an operator still being typed is there', () => {
    mocks.view = 'search';
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    let view: ReturnType<typeof useSoupView> | undefined;
    const Probe = () => {
      view = useSoupView();
      return null;
    };
    render(() => (
      <QueryClientProvider client={client}>
        <SoupViewContextProvider>
          <Probe />
        </SoupViewContextProvider>
      </QueryClientProvider>
    ));

    try {
      view?.initialize();
      view?.setSearchText('');
      expect(view?.searchAwaitingInput()).toBe(true);
      view?.setSearchText('type:');
      expect(view?.searchAwaitingInput()).toBe(true);
      view?.setSearchText('launch');
      expect(view?.searchAwaitingInput()).toBe(false);
    } finally {
      mocks.view = 'home';
    }
  });

  it('lists a sender alone in Search through the service, without waiting for a word', () => {
    mocks.view = 'search';
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    let view: ReturnType<typeof useSoupView> | undefined;
    const Probe = () => {
      view = useSoupView();
      return null;
    };
    render(() => (
      <QueryClientProvider client={client}>
        <SoupViewContextProvider>
          <Probe />
        </SoupViewContextProvider>
      </QueryClientProvider>
    ));

    try {
      view?.initialize();
      view?.provideOperatorLookup(() => ({
        ...NO_SEARCH_OPERATOR_NAMES,
        userId: 'macro|viewer@example.com',
      }));
      view?.setSearchText('type:channel');
      expect(view?.searchAwaitingInput()).toBe(false);
      // The service lists what a sender sent, which the feed can't check.
      view?.setSearchText('type:channel from:me');
      expect(view?.searchAwaitingInput()).toBe(false);
      view?.setSearchText('type:channel from:me launch');
      expect(view?.searchAwaitingInput()).toBe(false);
      // A service from before senders listed alone refuses one: that reads as
      // waiting for a word, as it did then, not as a failed search.
      view?.setSearchText('type:channel from:me');
      mocks.serviceError = new ThrownResultError([
        {
          code: 'OPERATORS_NEED_A_WORD',
          message: 'type a word to search for beside the operators',
        },
      ]);
      expect(view?.searchAwaitingInput()).toBe(true);
      expect(view?.source.error()).toBeNull();
    } finally {
      mocks.view = 'home';
    }
  });

  it('waits for a word in Search when every word is one a minus leaves out', () => {
    mocks.view = 'search';
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    let view: ReturnType<typeof useSoupView> | undefined;
    const Probe = () => {
      view = useSoupView();
      return null;
    };
    render(() => (
      <QueryClientProvider client={client}>
        <SoupViewContextProvider>
          <Probe />
        </SoupViewContextProvider>
      </QueryClientProvider>
    ));

    try {
      view?.initialize();
      view?.provideOperatorLookup(() => NO_SEARCH_OPERATOR_NAMES);
      // The service refuses minus words alone, and the feed can't leave
      // anything out by a word.
      view?.setSearchText('-draft');
      expect(view?.searchAwaitingInput()).toBe(true);
      view?.setSearchText('type:doc -draft');
      expect(view?.searchAwaitingInput()).toBe(true);
      view?.setSearchText('budget -draft');
      expect(view?.searchAwaitingInput()).toBe(false);
      // Mail's search runs on them alone.
      view?.setSearchText('type:email -draft');
      expect(view?.searchAwaitingInput()).toBe(false);
    } finally {
      mocks.view = 'home';
    }
  });

  it('asks the server for names in the direction the viewer chose', () => {
    mocks.view = 'companies';
    const client = new QueryClient({
      defaultOptions: { queries: { retry: false } },
    });
    let view: ReturnType<typeof useSoupView> | undefined;
    const Probe = () => {
      view = useSoupView();
      return null;
    };
    render(() => (
      <QueryClientProvider client={client}>
        <SoupViewContextProvider>
          <Probe />
        </SoupViewContextProvider>
      </QueryClientProvider>
    ));

    try {
      view?.initialize();
      view?.soup.sort.setAll(['name']);
      expect(mocks.itemsInput?.()).toMatchObject({
        limit: 100,
        sortMethod: 'NAME',
        sortDirection: 'ASC',
      });

      view?.soup.sort.flip('name');
      expect(mocks.itemsInput?.()).toMatchObject({
        limit: 100,
        sortMethod: 'NAME',
        sortDirection: 'DESC',
      });

      // Reversing a timestamp sort still only reorders the loaded rows.
      view?.soup.sort.setAll(['updated_at']);
      view?.soup.sort.flip('updated_at');
      const latest = mocks.itemsInput?.() as { sortDirection?: string };
      expect(latest).toMatchObject({ limit: 100, sortMethod: 'UPDATED_AT' });
      expect(latest.sortDirection).toBeUndefined();
    } finally {
      mocks.view = 'home';
    }
  });
});

describe('Search without typed search', () => {
  it('searches for what is typed, operators included', () => {
    mocks.typedSearch = false;
    const view = mountSearchView();
    view.initialize();
    view.provideOperatorLookup(() => NO_SEARCH_OPERATOR_NAMES);
    expect(view.typedSearch()).toBe(false);

    view.setSearchText('type:');
    expect(view.searchAwaitingInput()).toBe(false);
    view.setSearchText('type:channel from:me');
    expect(view.searchAwaitingInput()).toBe(false);
    view.setSearchText('-draft');
    expect(view.searchAwaitingInput()).toBe(false);
  });

  it('sends a type picked from the filter row as typed search sends type:', () => {
    vi.useFakeTimers();
    const serviceQuery = (
      typed: boolean,
      search: (view: ReturnType<typeof useSoupView>) => void
    ) => {
      mocks.typedSearch = typed;
      const view = mountSearchView();
      view.initialize();
      view.provideOperatorLookup(() => NO_SEARCH_OPERATOR_NAMES);
      search(view);
      vi.advanceTimersByTime(2000);
      const request = mocks.searchInput?.() as { body: { query: string } };
      cleanup();
      return request.body.query;
    };
    const picked = serviceQuery(false, (view) => {
      view.queryFilters.replace(
        compileSearchQuery(
          searchFiltersSchema.parse({ type: 'document-or-file' })
        )
      );
      view.soup.predicates.set(({ andIds }) => ({
        and: andIds,
        or: ['document-or-file'],
      }));
      view.setSearchText('pr');
    });
    // The filters can't leave tasks out of the documents; `type:doc` can.
    expect(picked).toBe('type:doc pr');
    expect(picked).toBe(
      serviceQuery(true, (view) => view.setSearchText('type:doc pr'))
    );
    expect(serviceQuery(false, (view) => view.setSearchText('pr'))).toBe('pr');
    // Two types picked are alternatives, as two typed type: are.
    const both = serviceQuery(false, (view) => {
      view.soup.predicates.set(({ andIds }) => ({
        and: andIds,
        or: ['document-or-file', 'task'],
      }));
      view.setSearchText('pr');
    });
    expect(both).toBe('type:doc type:task pr');
    expect(both).toBe(
      serviceQuery(true, (view) => view.setSearchText('type:doc type:task pr'))
    );
  });

  it('opens on the filters it was given, as its filter row picks them', () => {
    const taskFilters = SEARCH_INDEX_SEEDS.task;

    mocks.typedSearch = false;
    const plain = mountSearchView();
    plain.initialize({ initialQuery: taskFilters });
    expect(plain.queryFilters.state).toEqual(
      expect.objectContaining({ include: taskFilters.include })
    );
    cleanup();

    // Typed search keeps its filters in the field, so only the preset applies.
    mocks.typedSearch = true;
    const typed = mountSearchView();
    typed.initialize({ initialQuery: taskFilters });
    expect(typed.queryFilters.state).not.toEqual(
      expect.objectContaining({ include: taskFilters.include })
    );
  });

  // A flag that loads after Search opened mustn't leave filters the typed
  // field can't show.
  it('drops the filter row’s filters when typed search turns on', () => {
    const taskFilters = SEARCH_INDEX_SEEDS.task;
    const [typedSearch, setTypedSearch] = createSignal(false);
    mocks.typedSearchAccessor = typedSearch;
    const view = mountSearchView();
    view.initialize({ initialQuery: taskFilters });
    expect(view.queryFilters.state).toEqual(
      expect.objectContaining({ include: taskFilters.include })
    );

    setTypedSearch(true);
    expect(view.typedSearch()).toBe(true);
    expect(view.queryFilters.state).not.toEqual(
      expect.objectContaining({ include: taskFilters.include })
    );
  });
});

describe('Search results from the service', () => {
  it('lists what the service found in a channel the channel list has not loaded yet', () => {
    vi.useFakeTimers();
    const message = {
      type: 'channel_message',
      id: 'channel-launch:message-1',
      channelId: 'channel-launch',
      channelName: 'Launch',
      channelType: 'public',
      messageId: 'message-1',
      target: { messageId: 'message-1' },
      senderId: 'macro|ana@example.com',
      content: 'budget',
      name: 'Launch',
      ownerId: '',
      createdAt: 1,
      updatedAt: 1,
    };
    const task = {
      type: 'document',
      id: 'task-1',
      name: 'budget',
      subType: { type: 'task' },
      fileType: 'md',
      ownerId: '',
      createdAt: 1,
      updatedAt: 1,
    };
    mocks.serviceRows = [message, task];
    const view = mountSearchView();
    view.initialize();
    // The lookup knows no channel yet; the service resolved `launch` itself.
    view.provideOperatorLookup(() => NO_SEARCH_OPERATOR_NAMES);

    for (const typed of ['in:#launch budget', 'in:launch budget']) {
      view.setSearchText(typed);
      vi.advanceTimersByTime(400);
      const ids = view.rows().map((row) => row.original.id);
      expect(ids, typed).toContain('channel-launch:message-1');
      // `in:` still keeps the results to the kinds it reaches.
      expect(ids, typed).not.toContain('task-1');
    }
  });
});

describe('Operators alone while their names load', () => {
  it('shows loading rather than nothing found until the names arrive', () => {
    vi.useFakeTimers();
    const [loaded, setLoaded] = createSignal(false);
    const view = mountSearchView();
    view.initialize();
    view.provideOperatorLookup(() => ({
      ...NO_SEARCH_OPERATOR_NAMES,
      tags: (name) =>
        loaded() && name === 'finance'
          ? [{ propertyId: 'tags-1', optionId: 'finance-1' }]
          : [],
      pending: (kind) => kind === 'tag' && !loaded(),
    }));
    view.setSearchText('tag:finance');
    vi.advanceTimersByTime(400);

    expect(view.source.isFetching(), 'shown loading').toBe(true);
    expect(view.source.isLoading(), 'the load trace waits too').toBe(true);
    expect(view.rows()).toEqual([]);

    setLoaded(true);
    expect(view.source.isFetching()).toBe(false);
    expect(view.source.isLoading()).toBe(false);
  });
});

describe('Search keeping the last results through a new type:', () => {
  const task = {
    type: 'document',
    id: 'task-1',
    name: 'birds',
    subType: { type: 'task' },
    fileType: 'md',
    ownerId: '',
    createdAt: 1,
    updatedAt: 1,
  };
  const doc = {
    type: 'document',
    id: 'doc-1',
    name: 'birds',
    fileType: 'md',
    ownerId: '',
    createdAt: 1,
    updatedAt: 1,
  };
  const ids = (view: ReturnType<typeof useSoupView>) =>
    view.rows().map((row) => row.original.id);

  it('keeps the last rows, filtered as they were found, until the new rows arrive', () => {
    vi.useFakeTimers();
    mocks.serviceRows = [task];
    const view = mountSearchView();
    view.initialize();
    view.provideOperatorLookup(() => NO_SEARCH_OPERATOR_NAMES);
    view.setSearchText('type:task birds');
    vi.advanceTimersByTime(400);
    expect(ids(view)).toEqual(['task-1']);

    view.setSearchText('type:doc birds');
    expect(ids(view), 'kept while the next search loads').toEqual(['task-1']);

    mocks.serviceRows = [doc];
    vi.advanceTimersByTime(400);
    expect(ids(view)).toEqual(['doc-1']);
  });

  it('keeps them while the new request is out', () => {
    vi.useFakeTimers();
    mocks.serviceRows = [task];
    const view = mountSearchView();
    view.initialize();
    view.provideOperatorLookup(() => NO_SEARCH_OPERATOR_NAMES);
    view.setSearchText('type:task birds');
    vi.advanceTimersByTime(400);

    mocks.setServiceState?.({ placeholder: true, fetching: true });
    view.setSearchText('type:doc birds');
    vi.advanceTimersByTime(400);
    expect(ids(view), 'while the request is out').toEqual(['task-1']);

    mocks.serviceRows = [doc];
    mocks.setServiceState?.({ placeholder: false, fetching: false });
    expect(ids(view)).toEqual(['doc-1']);
  });

  it('shows a cached search’s rows at once while it refreshes', () => {
    vi.useFakeTimers();
    mocks.serviceRows = [doc];
    const view = mountSearchView();
    view.initialize();
    view.provideOperatorLookup(() => NO_SEARCH_OPERATOR_NAMES);
    view.setSearchText('type:doc birds');
    vi.advanceTimersByTime(400);

    // The last search refetches in the background as the next is typed.
    mocks.setServiceState?.({ placeholder: false, fetching: true });
    view.setSearchText('type:task birds');
    expect(ids(view), 'kept while the debounce runs').toEqual(['doc-1']);
    // The cached rows of the search typed, refetching in the background.
    mocks.serviceRows = [task];
    vi.advanceTimersByTime(400);
    expect(ids(view)).toEqual(['task-1']);
  });

  it('marks the last search’s rows as kept only while the next one loads', () => {
    vi.useFakeTimers();
    mocks.serviceRows = [task];
    const view = mountSearchView();
    view.initialize();
    view.provideOperatorLookup(() => NO_SEARCH_OPERATOR_NAMES);
    view.setSearchText('type:task birds');
    vi.advanceTimersByTime(400);
    expect(view.isKeptSearchRow('task-1')).toBe(false);

    mocks.setServiceState?.({ placeholder: true, fetching: true });
    view.setSearchText('type:doc birds');
    vi.advanceTimersByTime(400);
    expect(view.isKeptSearchRow('task-1')).toBe(true);

    mocks.serviceRows = [doc];
    mocks.setServiceState?.({ placeholder: false, fetching: false });
    expect(view.isKeptSearchRow('task-1')).toBe(false);
    expect(view.isKeptSearchRow('doc-1')).toBe(false);
  });

  it('counts the new text’s own name matches as the new search’s, not kept', () => {
    vi.useFakeTimers();
    const plan = { ...task, id: 'task-plan', name: 'birds plan' };
    mocks.serviceRows = [plan, task];
    mocks.localPool = [{ data: plan }];
    const view = mountSearchView();
    view.initialize();
    view.provideOperatorLookup(() => NO_SEARCH_OPERATOR_NAMES);
    view.setSearchText('birds');
    vi.advanceTimersByTime(400);

    mocks.setServiceState?.({ placeholder: true, fetching: true });
    view.setSearchText('birds plan');
    vi.advanceTimersByTime(100);
    expect(view.isKeptSearchRow('task-plan'), 'a name match').toBe(false);
    expect(view.isKeptSearchRow('task-1'), 'the last search’s').toBe(true);
  });

  it.each([
    ['operators on', true],
    ['operators off', false],
  ])(
    'keeps them under Searching… while a new search reads on through empty pages (%s)',
    async (_, operators) => {
      vi.useFakeTimers();
      mocks.typedSearch = operators;
      mocks.pagesByQuery = { birds: [[task]], kites: [[], [], [doc]] };
      const view = mountSearchView();
      view.initialize();
      view.provideOperatorLookup(() => NO_SEARCH_OPERATOR_NAMES);
      view.setSearchText('birds');
      vi.advanceTimersByTime(400);
      expect(ids(view)).toEqual(['task-1']);

      view.setSearchText('kites');
      vi.advanceTimersByTime(400);
      // Its first page held nothing; it reads on.
      expect(ids(view), 'kept while it reads on').toEqual(['task-1']);
      expect(view.isSearchServiceLoading(), 'shown as searching').toBe(true);
      expect(view.isKeptSearchRow('task-1'), 'Enter leaves it').toBe(true);
      expect(view.source.isFetchingNextPage(), 'not more of a list').toBe(
        false
      );

      await vi.waitFor(() => expect(ids(view)).toEqual(['doc-1']));
      expect(view.isKeptSearchRow('doc-1')).toBe(false);
      expect(view.isSearchServiceLoading()).toBe(false);
    }
  );

  it('keeps nothing when the same search reads on again', async () => {
    vi.useFakeTimers();
    mocks.pagesByQuery = { birds: [[task], [], []] };
    const view = mountSearchView();
    view.initialize();
    view.provideOperatorLookup(() => NO_SEARCH_OPERATOR_NAMES);
    view.setSearchText('birds');
    vi.advanceTimersByTime(400);
    expect(ids(view)).toEqual(['task-1']);

    // Its one row is deleted; pages remain, so it reads on again.
    mocks.setDropped?.(['task-1']);
    expect(ids(view)).toEqual([]);
    expect(view.isKeptSearchRow('task-1')).toBe(false);
  });

  it('lists only what the typed type allows once a search has settled', () => {
    vi.useFakeTimers();
    mocks.serviceRows = [task, doc];
    const view = mountSearchView();
    view.initialize();
    view.provideOperatorLookup(() => NO_SEARCH_OPERATOR_NAMES);
    view.setSearchText('type:doc birds');
    vi.advanceTimersByTime(400);
    expect(ids(view)).toEqual(['doc-1']);
  });
});

describe('Search reading on through pages without a row', () => {
  const doc = (id: string) => ({
    type: 'document',
    id,
    name: 'Report',
    fileType: 'md',
    ownerId: '',
    createdAt: 1,
    updatedAt: 1,
  });
  const ids = (view: ReturnType<typeof useSoupView>) =>
    view.source.data().map((entity) => entity.id);
  const searchFor = (text: string) => {
    vi.useFakeTimers();
    const view = mountSearchView();
    view.initialize();
    view.provideOperatorLookup(() => NO_SEARCH_OPERATOR_NAMES);
    view.setSearchText(text);
    vi.advanceTimersByTime(400);
    return view;
  };

  it('reads past empty pages to the first row', async () => {
    mocks.servicePages = [[], [], [], [doc('found')], [doc('later')]];
    const view = searchFor('has:attachment');

    await vi.waitFor(() => expect(ids(view)).toContain('found'));
    expect(mocks.pageReads).toBe(3);
    expect(ids(view)).not.toContain('later');
    expect(view.source.isFetching()).toBe(false);
    expect(view.source.stoppedShort?.()).toBe(false);
  });

  it('stops after a few empty pages, then reads on when asked', async () => {
    mocks.servicePages = [[], [], [], [], [], [], [], [doc('found')]];
    const view = searchFor('has:attachment');

    await vi.waitFor(() => expect(view.source.stoppedShort?.()).toBe(true));
    expect(mocks.pageReads).toBe(MAX_PAGES_PER_LOAD - 1);
    expect(view.source.isFetching(), 'not nothing found').toBe(false);
    expect(ids(view)).toEqual([]);

    await view.source.fetchNextPage();
    await vi.waitFor(() => expect(ids(view)).toContain('found'));
    expect(view.source.stoppedShort?.()).toBe(false);
  });

  it('ends at the last page', async () => {
    mocks.servicePages = [[], []];
    const view = searchFor('has:attachment');

    await vi.waitFor(() => expect(mocks.pageReads).toBe(1));
    expect(view.source.hasNextPage()).toBe(false);
    expect(view.source.isFetching()).toBe(false);
    expect(view.source.stoppedShort?.()).toBe(false);
  });

  it('offers Search further to retry a page that failed', async () => {
    mocks.servicePages = [[], [], [doc('found')]];
    mocks.failRead = 1;
    const view = searchFor('has:attachment');

    await vi.waitFor(() => expect(view.source.stoppedShort?.()).toBe(true));
    expect(mocks.pageReads).toBe(1);
    expect(view.source.isFetching(), 'not loading forever').toBe(false);

    await view.source.fetchNextPage();
    await vi.waitFor(() => expect(ids(view)).toContain('found'));
    expect(view.source.stoppedShort?.()).toBe(false);
  });

  it('reads no more pages when only the spacing changes', async () => {
    mocks.servicePages = Array.from({ length: 8 }, () => []);
    const view = searchFor('has:attachment');
    await vi.waitFor(() => expect(view.source.stoppedShort?.()).toBe(true));

    view.setSearchText('has:attachment ');
    vi.advanceTimersByTime(400);
    await vi.advanceTimersByTimeAsync(100);

    expect(mocks.pageReads).toBe(MAX_PAGES_PER_LOAD - 1);
    expect(view.source.stoppedShort?.()).toBe(true);
  });

  it('reads past empty pages of operators the list shows alone', async () => {
    mocks.feedPages = [[], [], [doc('found')]];
    const view = searchFor('type:doc');

    await vi.waitFor(() => expect(ids(view)).toContain('found'));
    expect(mocks.pageReads).toBe(2);
  });
});
