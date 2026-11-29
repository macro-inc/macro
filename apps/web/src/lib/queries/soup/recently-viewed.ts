import {
  compileToAst,
  defineQueryFilters,
  queryStateFrom,
} from '@app/features/next-soup/filters/filter-store';
import {
  keepPreviousData,
  queryOptions,
  useQuery,
} from '@tanstack/solid-query';
import { queryClient } from '../client';
import { makeGraphqlSoupInput } from './graphql/ast';
import { fetchGraphqlSoupPage } from './graphql/fetch-page';
import { graphqlSoupEntity } from './graphql/soup-entity';
import type { SoupAstItemsQueryArgs } from './items';
import { soupKeys } from './keys';

// Only the fields needed to merge viewedAt into history items.
type RecentlyViewedItem = {
  id: string;
  viewedAt: string | undefined;
};

const RECENTLY_VIEWED_LIMIT = 50;
const RECENTLY_VIEWED_STALE_TIME = 5 * 60 * 1000; // 5 minutes
const RECENTLY_VIEWED_GC_TIME = 10 * 60 * 1000; // 10 minutes

/**
 * Channels, chats, agent sessions, documents, email, folders and CRM
 * companies, most recently viewed first.
 */
export const RECENTLY_VIEWED_ARGS: SoupAstItemsQueryArgs = {
  params: { sort_method: 'viewed_at', limit: RECENTLY_VIEWED_LIMIT },
  body: compileToAst(
    queryStateFrom(
      defineQueryFilters(
        { include: { includeAgentSessions: true } },
        { skipTargets: ['chanf', 'cf', 'df', 'ef', 'pf', 'ccf'] }
      )
    )
  ),
};

const RECENTLY_VIEWED_INPUT = makeGraphqlSoupInput(RECENTLY_VIEWED_ARGS);

function recentlyViewedQueryKey() {
  return soupKeys.items(RECENTLY_VIEWED_ARGS).queryKey;
}

/** The viewed time of each recently viewed item, newest first. */
export async function fetchRecentlyViewed(): Promise<RecentlyViewedItem[]> {
  const page = await fetchGraphqlSoupPage(RECENTLY_VIEWED_INPUT, {
    requestPolicy: 'network-only',
  });
  return page.items.flatMap((record): RecentlyViewedItem[] => {
    const entity = graphqlSoupEntity(record);
    if (!entity) return [];
    // Joined, fired or listed, but never opened as a viewed item.
    if (
      entity.type === 'call' ||
      entity.type === 'foreign' ||
      entity.type === 'channel_thread' ||
      entity.type === 'calendar_event' ||
      entity.type === 'harness' ||
      entity.type === 'team'
    )
      return [];
    const viewedAt = 'viewedAt' in entity ? entity.viewedAt : undefined;
    return [
      {
        id: entity.id,
        viewedAt:
          viewedAt instanceof Date
            ? viewedAt.toISOString()
            : (viewedAt ?? undefined),
      },
    ];
  });
}

// Cached callbacks outlive the caller; only the plain request enters here.
function recentlyViewedQueryOptions() {
  return queryOptions({
    queryKey: recentlyViewedQueryKey(),
    queryFn: () => fetchRecentlyViewed(),
    staleTime: RECENTLY_VIEWED_STALE_TIME,
    gcTime: RECENTLY_VIEWED_GC_TIME,
    placeholderData: keepPreviousData,
  });
}

export function useRecentlyViewedSoupQuery() {
  return useQuery(() => recentlyViewedQueryOptions());
}

export function updateRecentlyViewedItem(itemId: string, viewedAt?: string) {
  queryClient.setQueryData<RecentlyViewedItem[]>(
    recentlyViewedQueryKey(),
    (prev) => {
      const filtered = prev?.filter((item) => item.id !== itemId) ?? [];
      const updatedItem = {
        id: itemId,
        viewedAt: viewedAt ?? new Date().toISOString(),
      };
      return [updatedItem, ...filtered.slice(0, RECENTLY_VIEWED_LIMIT - 1)];
    }
  );
}
