import {
  defineQueryFilters,
  soupInputFromQuery,
} from '@app/features/next-soup/filters/filter-store';
import { isSnippetEntity, type SnippetEntity } from '@entity';
import { queryReadyGate } from '@queries/gate';
import {
  QUICK_ACCESS_FEED_OPTIONS,
  useSoupItemsQuery,
} from '@queries/soup/items';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import { createMemo } from 'solid-js';

const STALE_TIME = 5 * 60 * 1000;

/** Snippet documents only, recently opened first. */
export const QUICK_ACCESS_SNIPPETS_INPUT: SoupInitialInput = soupInputFromQuery(
  defineQueryFilters({ include: { subType: ['snippet'] } }),
  { limit: 500, sort: { method: 'VIEWED_UPDATED' } }
).initial;

/**
 * Quick Access feed of all snippets the user can access — their own plus
 * team-shared ones.
 *
 * This is the parallel live source feeding the `'snippet'` bucket — the
 * recently-viewed history feed only covers snippets the user has opened,
 * this one widens the pool so the `;` menu lists team snippets the user has
 * never opened.
 */
export function useQuickAccessSnippetsQuery() {
  const query = useSoupItemsQuery(
    () => QUICK_ACCESS_SNIPPETS_INPUT,
    () => ({ ...QUICK_ACCESS_FEED_OPTIONS, staleTime: STALE_TIME })
  );

  const snippets = createMemo<SnippetEntity[]>(() =>
    queryReadyGate(query) ? query.data.entities.filter(isSnippetEntity) : []
  );

  return { query, snippets };
}
