import { createFreshSearch } from '@core/util/freshSort';
import {
  memberAddressMatch,
  otherMemberAddresses,
} from '@core/util/member-address-match';
import { matchesTokenSubsequences } from '@core/util/string';
import type { EntityItem, QuickAccessItem } from './types';

const isChannelItem = (item: QuickAccessItem) =>
  item.bucket === 'channel' || item.bucket === 'dm';

/** The addresses of a channel row's members other than `viewerId`. */
export function quickAccessMemberAddresses(
  item: QuickAccessItem,
  viewerId: string | undefined
): string[] {
  if (item.kind !== 'entity' || item.data.type !== 'channel') return [];
  return otherMemberAddresses(item.data.participantIds, viewerId);
}

const quickAccessSearch = (viewerId: string | undefined) =>
  createFreshSearch<QuickAccessItem>({
    config: { useViewedAt: true, commaSeparatedChannelMatch: true },
    getName: (item) => item.searchText,
    isChannelItem,
    getTimestamp: (item) => item.timestamps,
    getMemberAddresses: (item) => quickAccessMemberAddresses(item, viewerId),
  });

/** Filter a pending cache search without replacing its established ranking.
 * Match tokens as ordered subsequences, as cache_core/src/search.rs does; uFuzzy's
 * stricter matching would drop cached hits only to restore them on completion.
 * A channel row a query word holding `@` finds by another member's address
 * stays too. */
export function filterQuickAccessItems(
  items: QuickAccessItem[],
  query: string,
  viewerId?: string
): QuickAccessItem[] {
  if (!query.trim()) return items;
  const namesAnAddress = query.includes('@');
  return items.filter(
    (item) =>
      matchesTokenSubsequences(item.searchText, query) ||
      (namesAnAddress &&
        isChannelItem(item) &&
        memberAddressMatch(
          item.searchText,
          quickAccessMemberAddresses(item, viewerId),
          query
        ) !== undefined)
  );
}

/** Fuzzy-ranks entity candidates using the existing mentions semantics, and
 * finds channels by another member's address for a word holding `@`. */
export function searchQuickAccessItems(
  items: QuickAccessItem[],
  query: string,
  viewerId?: string
): QuickAccessItem[] {
  if (!query.trim()) return items;
  return quickAccessSearch(viewerId)(items, query).map(({ item }) => item);
}

/** Fuzzy-ranks entity candidates using the existing mentions semantics. */
export function searchQuickAccessEntities(
  items: EntityItem[],
  query: string
): EntityItem[] {
  return searchQuickAccessItems(items, query) as EntityItem[];
}
