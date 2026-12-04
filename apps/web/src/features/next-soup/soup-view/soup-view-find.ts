import {
  createListFindController,
  type ListFindController,
} from '@app/components/list/find/create-list-find-controller';
import { textMatchesTerm } from '@app/components/list/find/list-find-matches';
import { useListFindHotkeys } from '@app/components/list/find/use-list-find-hotkeys';
import type {
  SoupRow,
  SoupState,
} from '@app/features/next-soup/create-soup-state';
import { entityFindText } from '@entity/extractors/entity-title';
import { readSoupFindMatches } from '@queries/soup/find';
import type { Accessor } from 'solid-js';
import type { VirtualizerHandle } from 'virtua/solid';
import type { SoupViewFindQuery } from './soup-view-context';

/** A Soup row's find key: an item's id; headers and load-more rows have none. */
export const soupRowFindKey = (row: SoupRow): string | undefined =>
  row.getIsGrouped() || row.getIsLoadMore() ? undefined : row.id;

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
  findQuery: Accessor<SoupViewFindQuery | undefined>;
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
    reader: {
      listKey: () => {
        const query = options.findQuery();
        return query ? JSON.stringify(query.input) : undefined;
      },
      read: async (term, signal) => {
        const query = options.findQuery();
        if (!query) return undefined;
        return await readSoupFindMatches({
          input: query.input,
          term,
          signal,
          matches: (entity) =>
            query.shows(entity) &&
            textMatchesTerm(entityFindText(entity), term),
        });
      },
    },
    searchInList: options.searchInList,
    fallbackFocus: options.fallbackFocus,
  });

  useListFindHotkeys({ scopeId: options.scopeId, find });

  return find;
}
