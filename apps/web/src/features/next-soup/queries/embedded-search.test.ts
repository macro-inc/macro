import type * as FeatureFlags from '@core/constant/featureFlags';
import type { EntityData } from '@entity';
import {
  PROPERTY_OPTION_IDS,
  SYSTEM_PROPERTY_IDS,
} from '@property/identifiers';
import {
  firstPageRecord,
  recordedFirstPage,
} from '@queries/soup/graphql/first-page-golden';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { searchBrowseCases } from '../core/search-browse-cases.fixtures';
import {
  NO_SEARCH_OPERATOR_NAMES,
  type SearchOperatorLookup,
  searchOperatorFilters,
} from '../core/search-operator-filters';
import { searchQueryParts } from '../core/search-operators';
import { NIL_UUID, queryStateFrom } from '../filters/filter-store';
import { buildSoupSearchRequest } from './search-request';

const capture = vi.hoisted(() => ({
  serviceRows: [] as unknown[],
  browse: undefined as
    | { options: () => { enabled: boolean }; request: () => unknown }
    | undefined,
}));
const flags = vi.hoisted(() => ({ calendarSearch: true }));
vi.mock('@core/constant/featureFlags', async (importOriginal) => ({
  ...(await importOriginal<typeof FeatureFlags>()),
  isCalendarSearchUiEnabled: () => flags.calendarSearch,
}));
vi.mock('../../soup/search', () => ({
  createSearchState: () => ({
    data: () => capture.serviceRows,
    isLoading: () => false,
    error: () => undefined,
    hasNextPage: () => false,
    isFetchingNextPage: () => false,
    fetchNextPage: async () => {},
  }),
  useOptionalSearchContext: () => undefined,
}));
vi.mock('@queries/soup/items', () => ({
  useSoupItemsQuery: (
    request: () => unknown,
    options: () => { enabled: boolean }
  ) => {
    capture.browse = { request, options };
    return { isPending: false, isFetching: false };
  },
}));

const { createEmbeddedSearchSource, embeddedSearchBrowseInput } = await import(
  './embedded-search'
);

it('refreshes semantic browse filters from the authorized status catalog', () => {
  createRoot((dispose) => {
    const id = 'custom-completed-status';
    const [categories, setCategories] = createSignal(
      new Map([[id, 'completed' as const]])
    );
    createEmbeddedSearchSource({
      text: () => 'status:done',
      bindings: () => [],
      enabled: () => true,
      operatorLookup: () => ({
        ...NO_SEARCH_OPERATOR_NAMES,
        taskStatusCategories: categories(),
      }),
    });
    expect(JSON.stringify(capture.browse?.request())).toContain(id);
    setCategories(new Map());
    expect(JSON.stringify(capture.browse?.request())).not.toContain(id);
    dispose();
  });
});

it('keeps the channel messages the service found while the channel list is still loading', () => {
  createRoot((dispose) => {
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
    } as unknown as EntityData;
    const task = {
      type: 'document',
      id: 'task-1',
      name: 'budget',
      subType: { type: 'task' },
      fileType: 'md',
      ownerId: '',
      createdAt: 1,
      updatedAt: 1,
    } as unknown as EntityData;
    capture.serviceRows = [message, task];
    // The lookup knows no channel yet; the service resolved `launch` itself,
    // and `in:` still keeps the results to the kinds it reaches.
    for (const typed of ['in:launch budget', 'in:#launch budget']) {
      const source = createEmbeddedSearchSource({
        text: () => typed,
        bindings: () => [],
        enabled: () => true,
        operatorLookup: () => NO_SEARCH_OPERATOR_NAMES,
      });
      expect(source.items(), typed).toEqual([message]);
    }
    dispose();
  });
});

it("leaves out a channel by a member's address a minus word names, as the service does", () => {
  createRoot((dispose) => {
    const channel = (id: string, participantIds: string[]): EntityData => ({
      type: 'channel',
      id,
      name: 'Launch',
      channelType: 'public',
      participantIds,
      ownerId: '',
    });
    const withAna = channel('launch-ana', [
      'macro|viewer@example.com',
      'macro|ana@example.com',
    ]);
    const withBen = channel('launch-ben', [
      'macro|viewer@example.com',
      'macro|ben@example.com',
    ]);
    capture.serviceRows = [withAna, withBen];
    const source = createEmbeddedSearchSource({
      text: () => 'launch -ana@example.com',
      bindings: () => [],
      enabled: () => true,
      operatorLookup: () => NO_SEARCH_OPERATOR_NAMES,
      viewerId: () => 'macro|viewer@example.com',
    });
    expect(source.items()).toEqual([withBen]);
    dispose();
  });
});

// Phone search browses the Search view's query by the same rules, so the
// draft sends its first page and reads its pages.
it.each(Object.entries(searchBrowseCases()))(
  'sends the first page and input key phone search sends browsing %s',
  (text, operators) => {
    expect(firstPageRecord(embeddedSearchBrowseInput(operators))).toEqual(
      recordedFirstPage(`search.mobile.${text}`)
    );
  }
);

it('waits while the names an operator alone gives are still loading, then lists them', () => {
  createRoot((dispose) => {
    const [loaded, setLoaded] = createSignal(false);
    const lookup = (): SearchOperatorLookup => ({
      ...NO_SEARCH_OPERATOR_NAMES,
      tags: (name) =>
        loaded() && name === 'finance'
          ? [{ propertyId: 'prop-1', optionId: 'opt-finance' }]
          : [],
      pending: (kind) => kind === 'tag' && !loaded(),
    });
    const source = createEmbeddedSearchSource({
      text: () => 'tag:finance',
      bindings: () => [],
      enabled: () => true,
      operatorLookup: lookup,
    });
    expect(capture.browse?.options().enabled, 'the list is not asked').toBe(
      false
    );
    expect(source.loading(), 'shown loading, not as nothing found').toBe(true);
    expect(source.items()).toEqual([]);

    setLoaded(true);
    expect(capture.browse?.options().enabled).toBe(true);
    expect(JSON.stringify(capture.browse?.request())).toContain('opt-finance');
    dispose();
  });
});

const EXCLUDED_NIL = new RegExp(
  `\\{"not":\\{"literal":\\{"\\w+":"${NIL_UUID}"\\}\\}\\}`,
  'g'
);

/** A filter the NIL id shuts; an excluded NIL id (`not id=NIL`) leaves it open. */
const pinned = (filter: unknown) =>
  JSON.stringify(filter ?? {})
    .replace(EXCLUDED_NIL, '')
    .includes(NIL_UUID);

const FINANCE_LOOKUP: SearchOperatorLookup = {
  ...NO_SEARCH_OPERATOR_NAMES,
  tags: (name) =>
    name === 'finance' ? [{ propertyId: 'tags-1', optionId: 'finance-1' }] : [],
};

/** Each type's filter in what the draft browses for `typed` alone. */
const browseFilters = (typed: string) =>
  embeddedSearchBrowseInput(
    searchOperatorFilters(searchQueryParts(typed, []).read, FINANCE_LOOKUP)
  ).filters ?? {};

describe('browsing operators typed alone, as the Search view does', () => {
  afterEach(() => {
    flags.calendarSearch = true;
  });

  it('lists calendar events for type:calendar alone, and only them', () => {
    const filters = browseFilters('type:calendar');
    expect(pinned(filters.calendarEventFilter)).toBe(false);
    for (const target of [
      'documentFilter',
      'chatFilter',
      'projectFilter',
      'channelFilter',
      'callFilter',
    ] as const)
      expect(pinned(filters[target]), target).toBe(true);
    expect(pinned(filters.emailFilter?.tree), 'emailFilter').toBe(true);

    const both = browseFilters('type:calendar OR type:task');
    expect(pinned(both.calendarEventFilter)).toBe(false);
    expect(pinned(both.documentFilter)).toBe(false);
    expect(pinned(both.channelFilter)).toBe(true);
  });

  it('keeps calendar events out unless type: names them, and beside a tag', () => {
    for (const typed of [
      'type:task',
      'tag:finance',
      'type:calendar tag:finance',
    ])
      expect(pinned(browseFilters(typed).calendarEventFilter), typed).toBe(
        true
      );
  });

  it('follows calendar search as its flag turns on after loading', () => {
    flags.calendarSearch = false;
    expect(pinned(browseFilters('type:calendar').calendarEventFilter)).toBe(
      true
    );
    flags.calendarSearch = true;
    expect(pinned(browseFilters('type:calendar').calendarEventFilter)).toBe(
      false
    );
  });
});

it('keeps category inclusion on the existing exact-ID full-text contract before activation', () => {
  const state = queryStateFrom({
    include: {
      subType: ['task'],
      properties: [
        {
          propertyId: SYSTEM_PROPERTY_IDS.STATUS,
          type: 'select',
          value: PROPERTY_OPTION_IDS.STATUS.COMPLETED,
        },
        {
          propertyId: SYSTEM_PROPERTY_IDS.STATUS,
          type: 'select',
          value: PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS,
        },
      ],
    },
    taskStatusCategories: { include: ['completed'] },
  });
  const request = buildSoupSearchRequest(state, {
    query: 'release',
    matchType: 'partial',
  });
  expect(request.body.filters?.property_filters).toEqual([
    {
      property_definition_id: SYSTEM_PROPERTY_IDS.STATUS,
      option_ids: [PROPERTY_OPTION_IDS.STATUS.COMPLETED],
    },
  ]);
  expect(state.include.properties).toHaveLength(2);
});

it('preserves an explicit custom status while category search awaits activation', () => {
  const state = queryStateFrom({
    include: {
      subType: ['task'],
      properties: [
        {
          propertyId: SYSTEM_PROPERTY_IDS.STATUS,
          type: 'select',
          value: 'custom-finished',
        },
      ],
    },
    taskStatusCategories: { include: ['completed'] },
  });
  const request = buildSoupSearchRequest(
    state,
    { query: 'release', matchType: 'partial' },
    new Map([['custom-finished', 'completed' as const]])
  );
  expect(request.body.filters?.property_filters).toEqual([
    {
      property_definition_id: SYSTEM_PROPERTY_IDS.STATUS,
      option_ids: ['custom-finished'],
    },
  ]);
});

it('does not discard an unresolved exact status from the legacy search request', () => {
  const request = buildSoupSearchRequest(
    queryStateFrom({
      include: {
        subType: ['task'],
        properties: [
          {
            propertyId: SYSTEM_PROPERTY_IDS.STATUS,
            type: 'select',
            value: 'unresolved-status',
          },
        ],
      },
      taskStatusCategories: { include: ['completed'] },
    }),
    { query: 'release', matchType: 'partial' }
  );
  expect(request.body.filters?.property_filters).toEqual([
    {
      property_definition_id: SYSTEM_PROPERTY_IDS.STATUS,
      option_ids: ['unresolved-status'],
    },
  ]);
});

it('intersects an exact custom status with its authoritative category', () => {
  const request = buildSoupSearchRequest(
    queryStateFrom({
      include: {
        subType: ['task'],
        properties: [
          {
            propertyId: SYSTEM_PROPERTY_IDS.STATUS,
            type: 'select',
            value: 'custom-canceled',
          },
        ],
      },
      taskStatusCategories: { include: ['completed'] },
    }),
    { query: 'release', matchType: 'partial' },
    new Map([['custom-canceled', 'canceled' as const]])
  );
  expect(request.body.filters?.property_filters).toEqual([
    {
      property_definition_id: SYSTEM_PROPERTY_IDS.STATUS,
      option_ids: [NIL_UUID],
    },
  ]);
});

it('never widens a category after its only builtin has different stored metadata', () => {
  const request = buildSoupSearchRequest(
    queryStateFrom({
      include: { subType: ['task'] },
      taskStatusCategories: { include: ['backlog'] },
    }),
    { query: 'release', matchType: 'partial' },
    new Map([[PROPERTY_OPTION_IDS.STATUS.BACKLOG, 'unstarted' as const]])
  );
  expect(request.body.filters?.property_filters).toEqual([
    {
      property_definition_id: SYSTEM_PROPERTY_IDS.STATUS,
      option_ids: [NIL_UUID],
    },
  ]);
});
