import {
  createListFindController,
  type ListFindController,
  type ListFindReader,
} from '@app/components/list/find/create-list-find-controller';
import {
  type ListFindPager,
  textMatchesTerm,
} from '@app/components/list/find/list-find-matches';
import { useListFindHotkeys } from '@app/components/list/find/use-list-find-hotkeys';
import type {
  SoupRow,
  SoupState,
} from '@app/features/next-soup/create-soup-state';
import { entityFindText } from '@entity/extractors/entity-title';
import type { SoupFindQuery } from '@queries/soup/find';
import { createLiveSoupFindPager } from '@queries/soup/find-live';
import type { Accessor } from 'solid-js';
import type { VirtualizerHandle } from 'virtua/solid';

/** A Soup row's find key: an item's id; headers and load-more rows have none. */
export const soupRowFindKey = (row: SoupRow): string | undefined =>
  row.getIsGrouped() || row.getIsLoadMore() ? undefined : row.id;

/** Terms whose pages a list's find keeps, most recent last. */
const KEPT_TERMS = 8;

/**
 * The pages of a Soup list's own query, for a list find whose rows show
 * entities by `entityFindText`. The pages of the last few terms are kept for
 * the list's current query, so the same term again (the bar closed and
 * opened, or the text typed back) reads nothing.
 */
export function soupFindReader(
  findQuery: Accessor<SoupFindQuery | undefined>
): ListFindReader {
  const pagers = new Map<string, ListFindPager>();
  let pagersKey: string | undefined;
  const listKey = () => {
    const query = findQuery();
    return query ? JSON.stringify(query.input) : undefined;
  };
  return {
    listKey,
    pager: (term) => {
      const query = findQuery();
      const key = listKey();
      if (!query || !key) return undefined;
      if (key !== pagersKey) {
        pagers.clear();
        pagersKey = key;
      }
      const kept = pagers.get(term);
      if (kept) {
        pagers.delete(term);
        pagers.set(term, kept);
        return kept;
      }
      const pager = createLiveSoupFindPager({
        input: query.input,
        term,
        matches: (entity) =>
          query.shows(entity) && textMatchesTerm(entityFindText(entity), term),
      });
      pagers.set(term, pager);
      const oldest = pagers.keys().next().value;
      if (pagers.size > KEPT_TERMS && oldest !== undefined) {
        pagers.delete(oldest);
      }
      return pager;
    },
  };
}

/**
 * Cmd+F over a Soup list (`SoupView` and `SoupViewList`): finds in the rows
 * it shows, reads the rest of its own query in the background, and pages
 * the list (its flat pages, or a group's) to reach a match below them.
 */
export function createSoupViewFind(options: {
  viewKind: Accessor<string>;
  scopeId: string;
  soup: SoupState;
  rows: Accessor<readonly SoupRow[]>;
  findQuery: Accessor<SoupFindQuery | undefined>;
  root: Accessor<HTMLElement | undefined>;
  virtualizer: Accessor<VirtualizerHandle | undefined>;
  hasNextPage: () => boolean;
  fetchNextPage: () => Promise<void>;
  hasNextGroupPage: (group: string) => boolean;
  fetchNextGroupPage: (group: string) => Promise<void>;
  searchInList?: (text: string) => void;
  fallbackFocus: () => void;
}): ListFindController {
  const find = createListFindController({
    get viewKind() {
      return options.viewKind();
    },
    rows: options.rows,
    keyOf: soupRowFindKey,
    textOf: (row) => entityFindText(row.original),
    groupOf: (row) => row.group?.key,
    isHitShown: (hit) =>
      hit.group === undefined || options.soup.grouping.isExpanded(hit.group),
    root: options.root,
    scrollToIndex: (index) =>
      options.virtualizer()?.scrollToIndex(index, { align: 'center' }),
    firstVisibleIndex: () => {
      const handle = options.virtualizer();
      return handle?.findItemIndex(handle.scrollOffset);
    },
    paging: {
      hasMore: (hit) =>
        hit.group === undefined
          ? options.hasNextPage()
          : options.hasNextGroupPage(hit.group),
      loadMore: (hit) =>
        hit.group === undefined
          ? options.fetchNextPage()
          : options.fetchNextGroupPage(hit.group),
    },
    reader: soupFindReader(options.findQuery),
    searchInList: options.searchInList,
    fallbackFocus: options.fallbackFocus,
  });

  useListFindHotkeys({ scopeId: options.scopeId, find });

  return find;
}
