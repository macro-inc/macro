import { ENABLE_SEARCH_SERVICE } from '@core/constant/featureFlags';
import { useChannelDirectory } from '@core/context/channels';
import { throwOnErr } from '@core/util/result';
import type {
  ChannelMessageEntity,
  ContentHitData,
  EntityData,
  SearchData,
  WithSearch,
} from '@entity';
import { queryReadyGate } from '@queries/gate';
import { soupKeys } from '@queries/soup/keys';
import { straightenQuotes } from '@queries/soup/search-quotes';
import {
  followSearchReadStates,
  forgetMovedReadStates,
  keepRowsAcrossReadStates,
  NO_SEARCH_READ_STATES,
  readStatesAtFetch,
  withCachedReadStates,
} from '@queries/soup/search-read-state';
import {
  channelSearchMetadata,
  createSearchResponseItemMapper,
  mapChannelSearchResultItem,
} from '@queries/soup/transform-utils';
import {
  type ChannelSearchRequest,
  searchClient,
} from '@service-search/client';
import type { UnifiedSearchRequest } from '@service-search/generated/models';
import { getGraphqlSoupCacheHost } from '@service-storage/graphql-soup';
import {
  infiniteQueryOptions,
  keepPreviousData,
  useInfiniteQuery,
  useQueryClient,
} from '@tanstack/solid-query';
import { type Accessor, createMemo, createSignal } from 'solid-js';

export type SearchSoupQueryArgs = {
  params: {
    cursor?: string | null;
    page_size?: number;
  };
  body: UnifiedSearchRequest;
};

interface SearchQueryOptions {
  enabled?: boolean;
  staleTime?: number;
}

/**
 * The search service accepts a query from one character. It strips double
 * quotes, so text made only of quotes and spaces holds nothing to search for.
 */
export const validateSearchServiceText = (text: string) => {
  return straightenQuotes(text).replaceAll('"', '').trim().length > 0;
};

/** A hit by what it shows and where it leads, so a repeat counts once. */
const hitKey = (hit: ContentHitData) =>
  JSON.stringify([hit.type ?? null, hit.location ?? null, hit.content]);

/**
 * An entity's hits from two pages as one page lists them: content hits in
 * the order they came, the name highlight the first found, every sender term.
 */
function mergeSearchData(first: SearchData, later: SearchData): SearchData {
  const hits = [...(first.contentHitData ?? [])];
  const seen = new Set(hits.map(hitKey));
  for (const hit of later.contentHitData ?? []) {
    const key = hitKey(hit);
    if (seen.has(key)) continue;
    seen.add(key);
    hits.push(hit);
  }
  const terms = [
    ...new Set([
      ...(first.senderHighlightTerms ?? []),
      ...(later.senderHighlightTerms ?? []),
    ]),
  ];
  return {
    ...first,
    nameHighlight: first.nameHighlight ?? later.nameHighlight,
    senderHighlightTerms: terms.length > 0 ? terms : null,
    contentHitData: hits.length > 0 ? hits : null,
  };
}

/**
 * Each entity once, where it was first listed. A search page ends where its
 * result budget runs out, so an entity whose hits fall on both sides of that
 * point (a thread's messages, a chat's name and content) comes back on the
 * next page too; its hits there join its row.
 */
function mergeRepeatedEntities(
  entities: readonly WithSearch<EntityData>[]
): WithSearch<EntityData>[] {
  const rows: WithSearch<EntityData>[] = [];
  const at = new Map<string, number>();
  for (const entity of entities) {
    const key = `${entity.type}:${entity.id}`;
    const index = at.get(key);
    const first = index === undefined ? undefined : rows[index];
    if (index === undefined || !first) {
      at.set(key, rows.length);
      rows.push(entity);
      continue;
    }
    rows[index] = {
      ...first,
      search: mergeSearchData(first.search, entity.search),
    };
  }
  return rows;
}

function searchRows(
  channels: Parameters<typeof createSearchResponseItemMapper>[0],
  searchQuery: string
) {
  const mapSearchResponseItem = createSearchResponseItemMapper(channels);
  return keepRowsAcrossReadStates((pages, readStates) =>
    mergeRepeatedEntities(
      pages.flatMap((page) =>
        withCachedReadStates(
          page.results
            .flatMap((result) => mapSearchResponseItem(result, searchQuery))
            .filter((entity): entity is WithSearch<EntityData> => !!entity),
          page.readStatesAtFetch,
          readStates
        )
      )
    )
  );
}

// Only plain request values and the search's rows enter the cached callbacks.
function searchSoupQueryOptions(
  args: SearchSoupQueryArgs,
  rows: ReturnType<typeof searchRows>,
  enabled: boolean,
  staleTime: number | undefined
) {
  return infiniteQueryOptions({
    queryKey: soupKeys.search({ params: args.params, body: args.body })
      .queryKey,
    queryFn: async (ctx) => {
      const page = await throwOnErr(
        async () =>
          await searchClient.search(
            {
              params: ctx.pageParam,
              request: { ...args.body },
            },
            { signal: ctx.signal }
          )
      );
      return {
        ...page,
        readStatesAtFetch: await readStatesAtFetch(
          getGraphqlSoupCacheHost(),
          page.results
        ),
      };
    },
    initialPageParam: {
      cursor: null as string | null,
      page_size: args.params.page_size,
    },
    getNextPageParam: (lastPage) => {
      if (!lastPage.next_cursor) return;
      return {
        cursor: lastPage.next_cursor,
        page_size: args.params.page_size,
      };
    },
    select: (data) => rows.rows(data.pages),
    enabled: enabled,
    // An undefined staleTime would replace the client default, not inherit it.
    ...(staleTime === undefined ? {} : { staleTime }),
    placeholderData: keepPreviousData,
  });
}

export const useSearchSoupQuery = (
  args: Accessor<SearchSoupQueryArgs>,
  options?: Accessor<SearchQueryOptions>
) => {
  const request = createMemo(() => {
    const body = args().body;
    return {
      ...body,
      query: body.query?.trim(),
    };
  });

  const validSearch = createMemo(() => {
    return validateSearchServiceText(request().query);
  });

  const enabled = createMemo(() => {
    if (options?.().enabled === false) return false;

    return ENABLE_SEARCH_SERVICE && validSearch();
  });

  const { channels } = useChannelDirectory();
  const channelMetadata = createMemo(() => channelSearchMetadata(channels()));
  const searchQuery = createMemo(() => request().query);
  const rows = createMemo(() => searchRows(channelMetadata(), searchQuery()));
  const [readStates, setReadStates] = createSignal(NO_SEARCH_READ_STATES);
  // New options make solid-query write the whole result again, so the query
  // selects its rows again only for read states that change them.
  const rowsChanges = createMemo(
    (changes: number) => (rows().follow(readStates()) ? changes + 1 : changes),
    0
  );

  const queryOptions = createMemo(() => {
    rowsChanges();
    return searchSoupQueryOptions(
      { params: args().params, body: request() },
      rows(),
      enabled(),
      options?.().staleTime
    );
  });
  const query = useInfiniteQuery(queryOptions);
  const cacheHost = createMemo(() => getGraphqlSoupCacheHost());
  followSearchReadStates(
    cacheHost,
    () => (queryReadyGate(query) ? query.data : undefined),
    setReadStates
  );
  forgetMovedReadStates(
    useQueryClient(),
    () => queryOptions().queryKey,
    () => query.dataUpdatedAt,
    readStates
  );
  return query;
};

type SearchChannelQueryArgs = {
  params: {
    cursor?: string | null;
    page_size?: number;
  };
  body: ChannelSearchRequest;
};

function searchChannelQueryOptions(
  args: SearchChannelQueryArgs,
  channels: ReadonlyArray<{ id: string; name?: string | null }>,
  enabled: boolean
) {
  return infiniteQueryOptions({
    queryKey: ['search-channel', args.params, args.body] as const,
    queryFn: async (ctx) => {
      return throwOnErr(
        async () =>
          await searchClient.searchChannel(
            {
              params: ctx.pageParam,
              request: { ...args.body },
            },
            { signal: ctx.signal }
          )
      );
    },
    initialPageParam: {
      cursor: null as string | null,
      page_size: args.params.page_size,
    },
    getNextPageParam: (lastPage) => {
      if (!lastPage.next_cursor) return;
      return {
        cursor: lastPage.next_cursor,
        page_size: args.params.page_size,
      };
    },
    select: (data) => {
      const items = data.pages.flatMap((page) =>
        page.results.flatMap((item) =>
          mapChannelSearchResultItem(item, channels)
        )
      ) as WithSearch<ChannelMessageEntity>[];
      // stable per query so first page is enough
      const totalCount = data.pages[0]?.total_count;
      return { items, totalCount, pageCount: data.pages.length };
    },
    enabled: enabled,
    placeholderData: keepPreviousData,
  });
}

/**
 * Hits the channel-only `/search/channel` endpoint. Use this for the in-channel
 * find-bar so we can pass `sort: 'thread'` (PR #3150) — unified search doesn't
 * accept that field. Response transforms identical to the unified path's
 * `channel` case via the shared `mapChannelSearchResultItem` helper.
 */
export const useSearchChannelQuery = (
  args: Accessor<SearchChannelQueryArgs>,
  options?: Accessor<SearchQueryOptions>
) => {
  const { channels } = useChannelDirectory();

  const request = createMemo(() => {
    const body = args().body;
    return {
      ...body,
      query: body.query?.trim(),
    };
  });

  // A sender's messages need no words to search for.
  const validSearch = createMemo(() => {
    const { query, sender_ids } = request();
    if (query && validateSearchServiceText(query)) return true;
    return !query && (sender_ids?.length ?? 0) > 0;
  });

  const enabled = createMemo(() => {
    if (options?.().enabled === false) return false;
    return ENABLE_SEARCH_SERVICE && validSearch();
  });

  const channelNames = createMemo(() =>
    channels().map(({ id, name }) => ({ id, name }))
  );
  return useInfiniteQuery(() =>
    searchChannelQueryOptions(
      { params: args().params, body: request() },
      channelNames(),
      enabled()
    )
  );
};
