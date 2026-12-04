import {
  createListFindController,
  type ListFindController,
  type ListFindReader,
} from '@app/components/list/find/create-list-find-controller';
import { textMatchesTerm } from '@app/components/list/find/list-find-matches';
import { useListFindHotkeys } from '@app/components/list/find/use-list-find-hotkeys';
import type {
  SoupRow,
  SoupState,
} from '@app/features/next-soup/create-soup-state';
import { entityFindText } from '@entity/extractors/entity-title';
import type { SoupFindQuery, SoupFindSession } from '@queries/soup/find';
import { readLiveSoupFindMatches } from '@queries/soup/find-live';
import type { Accessor } from 'solid-js';
import type { VirtualizerHandle } from 'virtua/solid';

/** A Soup row's find key: an item's id; headers and load-more rows have none. */
export const soupRowFindKey = (row: SoupRow): string | undefined =>
  row.getIsGrouped() || row.getIsLoadMore() ? undefined : row.id;

/**
 * The background read of a Soup list's own query, for a list find whose rows
 * show entities by `entityFindText`.
 */
export function soupFindReader(
  findQuery: Accessor<SoupFindQuery | undefined>
): ListFindReader {
  const session: SoupFindSession = { rows: new Map() };
  return {
    listKey: () => {
      const query = findQuery();
      return query ? JSON.stringify(query.input) : undefined;
    },
    read: async (term, signal) => {
      const query = findQuery();
      if (!query) return undefined;
      return await readLiveSoupFindMatches({
        input: query.input,
        term,
        signal,
        session,
        matches: (entity) =>
          query.shows(entity) && textMatchesTerm(entityFindText(entity), term),
      });
    },
    reset: () => session.rows.clear(),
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
