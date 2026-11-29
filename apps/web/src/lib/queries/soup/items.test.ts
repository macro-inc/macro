import { createRoot } from 'solid-js';
import {
  afterEach,
  beforeEach,
  describe,
  expect,
  it,
  onTestFinished,
  vi,
} from 'vitest';

const flatQuery = vi.hoisted(() => makeGraphqlQuery(false));
const groupedQuery = vi.hoisted(() => makeGraphqlQuery(true));

function makeGraphqlQuery(enabled: boolean) {
  return {
    data: vi.fn(),
    error: vi.fn(),
    isSupported: vi.fn(() => true),
    isEnabled: vi.fn(() => enabled),
    isLoading: vi.fn(() => false),
    isFetching: vi.fn(() => false),
    isFetchingNextPage: vi.fn(() => false),
    isFetchNextPageError: vi.fn(() => false),
    isPlaceholderData: vi.fn(() => false),
    hasNextPage: vi.fn(() => false),
    hasPageData: vi.fn(() => false),
    fetchNextPage: vi.fn(async () => undefined),
    resetToInitialPage: vi.fn(),
    refresh: vi.fn(async () => undefined),
  };
}

vi.mock('./graphql/items', () => ({
  createGraphqlSoupAstItemsQuery: vi.fn(() => flatQuery),
}));
vi.mock('./graphql/grouped-items', () => ({
  createGraphqlGroupedSoupAstItemsQuery: vi.fn(() => groupedQuery),
}));

import {
  graphqlSoupFeedLists,
  refreshActiveGraphqlSoupQueries,
} from './graphql/active-queries';
import { makeGraphqlGroupedSoupInput } from './graphql/ast';
import { createGraphqlGroupedSoupAstItemsQuery } from './graphql/grouped-items';
import { createGraphqlSoupAstItemsQuery } from './graphql/items';
import { UntranslatableSoupListError } from './graphql/untranslatable';
import { type SoupAstItemsQuery, useSoupAstItemsQuery } from './items';

let disposeRoot: (() => void) | undefined;

function mountGroupedQuery(networkPaused = false): SoupAstItemsQuery {
  let query: SoupAstItemsQuery | undefined;
  createRoot((dispose) => {
    disposeRoot = dispose;
    query = useSoupAstItemsQuery(
      () => ({
        params: {},
        body: {},
        groupBy: {
          type: 'property',
          propertyDefinitionId: 'priority',
          entityType: 'TASK',
        },
      }),
      () => ({ networkPaused })
    );
  });
  return query!;
}

describe('Soup list facade', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  afterEach(() => {
    disposeRoot?.();
    disposeRoot = undefined;
  });

  it('reports continuation-page failures from the GraphQL list', () => {
    const query = mountGroupedQuery();
    groupedQuery.isFetchNextPageError.mockReturnValueOnce(true);
    expect(query.isFetchNextPageError).toBe(true);
    expect(query.isFetchNextPageError).toBe(false);
  });

  it('keeps paused GraphQL requests pending until data or an error arrives, unless disabled', () => {
    const query = mountGroupedQuery(true);
    expect(query.isLoading).toBe(false);
    expect(query.isPending).toBe(true);

    groupedQuery.data.mockReturnValueOnce({ entities: [] });
    expect(query.isPending).toBe(false);

    groupedQuery.error.mockReturnValueOnce(new Error('Request failed'));
    expect(query.isPending).toBe(false);

    groupedQuery.isEnabled.mockReturnValueOnce(false);
    expect(query.isPending).toBe(false);
  });

  it('forwards the channel list projection only to the flat GraphQL query', () => {
    createRoot((dispose) => {
      disposeRoot = dispose;
      useSoupAstItemsQuery(
        () => ({ params: {}, body: {} }),
        () => ({ enabled: true, graphqlProjection: 'channel-list' })
      );
    });
    const options = vi
      .mocked(createGraphqlSoupAstItemsQuery)
      .mock.calls[0][1]();
    expect(options.projection).toBe('channel-list');
  });

  it.each([
    [60_000, 60_000],
    ['static', Number.POSITIVE_INFINITY],
    [undefined, undefined],
  ] as const)(
    'forwards staleTime %s to the flat GraphQL query as %s',
    (staleTime, expected) => {
      createRoot((dispose) => {
        disposeRoot = dispose;
        useSoupAstItemsQuery(
          () => ({ params: {}, body: {} }),
          () => ({ enabled: true, staleTime })
        );
      });
      const options = vi
        .mocked(createGraphqlSoupAstItemsQuery)
        .mock.calls.at(-1)?.[1]();
      expect(options?.staleTime).toBe(expected);
    }
  );

  it.each(['inbox', 'drafts', 'sent', 'all'] as const)(
    'shows the error state for grouped %s mail, which GraphQL cannot translate, and reads nothing',
    async (emailView) => {
      vi.mocked(createGraphqlGroupedSoupAstItemsQuery).mockImplementationOnce(
        (args) => ({
          ...groupedQuery,
          // Use the real AST eligibility boundary, not the default supported mock.
          isSupported: () => {
            const request = args();
            if (!request.groupBy) return false;
            try {
              makeGraphqlGroupedSoupInput({
                ...request,
                groupBy: request.groupBy,
              });
              return true;
            } catch {
              return false;
            }
          },
          isEnabled: () => false,
          data: () => ({ cachedMail: true, entities: [], groups: [] }),
        })
      );
      const query = createRoot((dispose) => {
        disposeRoot = dispose;
        return useSoupAstItemsQuery(() => ({
          params: { sort_method: 'updated_at' },
          body: { emailView },
          groupBy: { type: 'date' },
        }));
      });

      expect(query.error).toBeInstanceOf(UntranslatableSoupListError);
      expect(query.fetchError).toBe(query.error);
      expect(query.isPending).toBe(false);
      await query.refetch();
      await query.fetchNextPage();
      await expect(query.refresh()).rejects.toBe(query.error);
      await refreshActiveGraphqlSoupQueries();
      expect(groupedQuery.refresh).not.toHaveBeenCalled();
      expect(groupedQuery.fetchNextPage).not.toHaveBeenCalled();
    }
  );

  it('uses GraphQL refetch and mutation-driven refresh', async () => {
    const query = mountGroupedQuery();

    expect(query.error).toBeNull();
    await query.refetch();
    expect(groupedQuery.refresh).toHaveBeenCalledOnce();

    vi.clearAllMocks();
    await refreshActiveGraphqlSoupQueries();

    // The refresh rebuilds every loaded page; resetting first would collapse
    // a scrolled list to its first page after each mutation.
    expect(groupedQuery.resetToInitialPage).not.toHaveBeenCalled();
    expect(groupedQuery.refresh).toHaveBeenCalledOnce();
  });
});

describe('Soup feed inserts', () => {
  afterEach(() => {
    disposeRoot?.();
    disposeRoot = undefined;
  });

  it('reads a grouped touched list again, which no insert reaches', async () => {
    vi.clearAllMocks();
    createRoot((dispose) => {
      disposeRoot = dispose;
      useSoupAstItemsQuery(() => ({
        params: { sort_method: 'touched_by_me' },
        body: {},
        groupBy: { type: 'date' },
      }));
    });

    const lists = await graphqlSoupFeedLists(
      'touched_by_me',
      'GraphqlSoupDocument:doc-1'
    );

    expect(lists.targets).toEqual([]);
    expect(lists.others).toHaveLength(1);
    await lists.others[0]();
    expect(groupedQuery.refresh).toHaveBeenCalledOnce();
  });

  it('inserts into a flat list the cache could not answer for', async () => {
    vi.clearAllMocks();
    const flat = Object.assign(flatQuery, {
      holds: () => false,
      insertTarget: () => '1|input',
      takesInserts: async () => 'unanswered' as const,
    });
    flat.isEnabled.mockReturnValue(true);
    onTestFinished(() => {
      flat.isEnabled.mockReturnValue(false);
      Object.assign(flat, {
        holds: undefined,
        insertTarget: undefined,
        takesInserts: undefined,
      });
    });
    createRoot((dispose) => {
      disposeRoot = dispose;
      useSoupAstItemsQuery(() => ({
        params: { sort_method: 'notified_at' },
        body: {},
      }));
    });

    const lists = await graphqlSoupFeedLists(
      'notified_at',
      'GraphqlSoupDocument:doc-1'
    );

    expect(lists.targets).toEqual([
      expect.objectContaining({ target: '1|input', unanswered: true }),
    ]);
    expect(lists.others).toEqual([]);
  });
});
