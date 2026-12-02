import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { PropertyDefinitionResponse } from '@service-properties/generated/schemas/propertyDefinitionResponse';
import { cleanup, render, screen } from '@solidjs/testing-library';
import { QueryClient, QueryClientProvider } from '@tanstack/solid-query';
import { createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { NO_SEARCH_OPERATOR_NAMES } from '../core/search-operator-filters';
import { SEARCH_INDEX_SEEDS } from '../core/search-query';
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
    view: 'home',
    typedSearch: true,
    typedSearchAccessor: undefined as (() => boolean) | undefined,
    serviceRows: undefined as unknown[] | undefined,
    statusDefinitions: undefined as
      | (() => PropertyDefinitionResponse[])
      | undefined,
  };
});

vi.mock('@queries/soup/items', () => ({
  useSoupItemsQuery: (
    input: () => unknown,
    options?: () => { meta?: unknown }
  ) => {
    input();
    const evaluated = options?.();
    // The view's own list is the one that resets its groups on refresh.
    if (evaluated && 'onBeforeGraphqlRefresh' in evaluated) {
      mocks.itemsInput = input;
    }
    mocks.itemsOptionsEvaluated(evaluated);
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
}));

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

vi.mock('@queries/soup/search', () => ({
  validateSearchServiceText: () => mocks.serviceRows !== undefined,
  useSearchSoupQuery: (input: () => unknown, options?: () => unknown) => {
    input();
    mocks.searchOptionsEvaluated(options?.());
    return {
      get data() {
        return mocks.serviceRows;
      },
      get isSuccess() {
        return mocks.serviceRows !== undefined;
      },
      isPlaceholderData: false,
      error: null,
      isLoading: false,
      isFetching: false,
      isFetchingNextPage: false,
      hasNextPage: false,
      fetchNextPage: vi.fn(),
    };
  },
}));
vi.mock('@app/features/soup/search', async (importOriginal) => ({
  ...(await importOriginal<object>()),
  useSearchContext: () => ({
    entityPool: () => () => [],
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
    expect(mocks.itemsOptionsEvaluated).toHaveBeenCalledTimes(2);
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

  it('waits for a word in Search when a sender is all the operators set', () => {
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
      // The feed can't check who sent a channel's messages.
      view?.setSearchText('type:channel from:me');
      expect(view?.searchAwaitingInput()).toBe(true);
      view?.setSearchText('type:channel from:me launch');
      expect(view?.searchAwaitingInput()).toBe(false);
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
