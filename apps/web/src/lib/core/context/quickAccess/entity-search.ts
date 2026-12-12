import { createFreshSearch } from '@core/util/freshSort';
import {
  memberAddressMatch,
  type OutsideMember,
  otherMemberAddresses,
  outsideMemberMatch,
} from '@core/util/member-address-match';
import { matchesTokenRuns, matchesTokenSubsequences } from '@core/util/string';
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

/** A channel row's outside members, on rows read from a cache record that
 * has them. */
export function quickAccessOutsideMembers(
  item: QuickAccessItem
): readonly OutsideMember[] | undefined {
  if (item.kind !== 'entity' || item.data.type !== 'channel') return undefined;
  return item.data.outsideMembers;
}

export type QuickAccessMatch = {
  /** Match each typed word only whole or as a run from a word's start. */
  unbrokenTermsOnly?: boolean;
};

const quickAccessSearch = (
  viewerId: string | undefined,
  { unbrokenTermsOnly = false }: QuickAccessMatch
) =>
  createFreshSearch<QuickAccessItem>({
    config: {
      useViewedAt: true,
      commaSeparatedChannelMatch: true,
      unbrokenTermsOnly,
    },
    getName: (item) => item.searchText,
    isChannelItem,
    getTimestamp: (item) => item.timestamps,
    getMemberAddresses: (item) => quickAccessMemberAddresses(item, viewerId),
    getOutsideMembers: quickAccessOutsideMembers,
  });

/** Filter a pending cache search without replacing its established ranking.
 * Match each token as cache_core/src/search.rs does for the same request: as
 * an ordered subsequence, or with `unbrokenTermsOnly` as an unbroken run;
 * uFuzzy's stricter matching would drop cached hits only to restore them on
 * completion. A channel row a query word holding `@` finds by another member's
 * address stays too, and so does one the cache found through an outside
 * member. */
export function filterQuickAccessItems(
  items: QuickAccessItem[],
  query: string,
  viewerId?: string,
  { unbrokenTermsOnly = false }: QuickAccessMatch = {}
): QuickAccessItem[] {
  if (!query.trim()) return items;
  const namesAnAddress = query.includes('@');
  const matchesName = unbrokenTermsOnly
    ? matchesTokenRuns
    : matchesTokenSubsequences;
  return items.filter((item) => {
    if (matchesName(item.searchText, query)) return true;
    if (!isChannelItem(item)) return false;
    if (
      namesAnAddress &&
      memberAddressMatch(
        item.searchText,
        quickAccessMemberAddresses(item, viewerId),
        query
      ) !== undefined
    )
      return true;
    const members = quickAccessOutsideMembers(item);
    return (
      !!members &&
      outsideMemberMatch(item.searchText, members, query, {
        unbrokenRuns: unbrokenTermsOnly,
      }) !== undefined
    );
  });
}

/** Fuzzy-ranks entity candidates using the existing mentions semantics, and
 * finds channels by another member's address for a word holding `@`, and
 * through an outside member after every name match. */
export function searchQuickAccessItems(
  items: QuickAccessItem[],
  query: string,
  viewerId?: string,
  match: QuickAccessMatch = {}
): QuickAccessItem[] {
  if (!query.trim()) return items;
  return quickAccessSearch(viewerId, match)(items, query).map(
    ({ item }) => item
  );
}

/** Fuzzy-ranks entity candidates using the existing mentions semantics. */
export function searchQuickAccessEntities(
  items: EntityItem[],
  query: string
): EntityItem[] {
  return searchQuickAccessItems(items, query) as EntityItem[];
}
