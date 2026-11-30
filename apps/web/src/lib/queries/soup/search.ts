import { ENABLE_SEARCH_SERVICE } from '@core/constant/featureFlags';
import { useChannelDirectory } from '@core/context/channels';
import { throwOnErr } from '@core/util/result';
import type { ChannelMessageEntity, EntityData, WithSearch } from '@entity';
import { soupKeys } from '@queries/soup/keys';
import { straightenQuotes } from '@queries/soup/search-quotes';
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
import {
  infiniteQueryOptions,
  keepPreviousData,
  useInfiniteQuery,
} from '@tanstack/solid-query';
import { type Accessor, createMemo } from 'solid-js';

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

// Only plain request values and channel metadata enter the cached callbacks.
function searchSoupQueryOptions(
  args: SearchSoupQueryArgs,
  channels: Parameters<typeof createSearchResponseItemMapper>[0],
  enabled: boolean,
  staleTime: number | undefined
) {
  const mapSearchResponseItem = createSearchResponseItemMapper(channels);
  return infiniteQueryOptions({
    queryKey: soupKeys.search({ params: args.params, body: args.body })
      .queryKey,
    queryFn: async (ctx) => {
      return throwOnErr(
        async () =>
          await searchClient.search(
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
      const searchQuery = args.body.query;
      return data.pages.flatMap((page) => {
        return page.results
          .flatMap((result) => mapSearchResponseItem(result, searchQuery))
          .filter((entity): entity is WithSearch<EntityData> => !!entity);
      });
    },
    enabled: enabled,
    // An undefined staleTime would replace the client default, not inherit it.
    ...(staleTime === undefined ? {} : { staleTime }),
    placeholderData: keepPreviousData,
    meta: { normalize: false },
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

  return useInfiniteQuery(() =>
    searchSoupQueryOptions(
      { params: args().params, body: request() },
      channelMetadata(),
      enabled(),
      options?.().staleTime
    )
  );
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
      return { items, totalCount };
    },
    enabled: enabled,
    placeholderData: keepPreviousData,
    meta: { normalize: false },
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
