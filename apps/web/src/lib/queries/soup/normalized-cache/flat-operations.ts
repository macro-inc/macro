import type { SoupApiItem, SoupPage } from '@service-storage/generated/schemas';
import {
  type InfiniteData,
  partialMatchKey,
  type QueryKey,
} from '@tanstack/solid-query';
import { queryClient } from '../../client';
import type { SoupAstItemsPage } from '../items';
import { soupKeys } from '../keys';
import { getNormalizationObjectKey, soupNormKey } from './normalizer';
import { getSoupQueryMeta } from './utils';

type FlatListData = InfiniteData<SoupPage | SoupAstItemsPage, unknown>;

/** Drop updated rows that no longer match a loaded flat list, retaining cursors. */
export function syncFlatQueries(
  entityId: string,
  entity: SoupApiItem,
  dependentKeys: readonly QueryKey[]
) {
  for (const queryKey of dependentKeys) {
    if (
      !partialMatchKey(queryKey, soupKeys.items._def) &&
      !partialMatchKey(queryKey, soupKeys.astItems._def)
    )
      continue;

    const query = queryClient.getQueryCache().find({ queryKey, exact: true });
    const filter = getSoupQueryMeta(query?.meta).itemFilter;
    if (!filter || filter(entity)) continue;

    queryClient.setQueryData<FlatListData>(queryKey, (previous) => {
      if (!previous) return previous;
      let changed = false;
      const pages = previous.pages.map((page) => {
        if (!Array.isArray(page.items)) return page;
        const items = page.items.filter(
          (item) => getNormalizationObjectKey(item) !== soupNormKey(entityId)
        );
        if (items.length === page.items.length) return page;
        changed = true;
        return { ...page, items };
      });
      return changed ? { ...previous, pages } : previous;
    });
  }
}
