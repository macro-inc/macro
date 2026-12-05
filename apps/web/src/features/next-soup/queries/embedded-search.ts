import type { EntityData } from '@entity';
import type { TaskStatusCategories } from '@property/utils/task-status';
import { queryReadyGate } from '@queries/gate';
import { useSoupItemsQuery } from '@queries/soup/items';
import { searchWantsAWord } from '@queries/soup/search-refusal';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import type { Accessor } from 'solid-js';
import { createMemo } from 'solid-js';
import { createSearchState, useOptionalSearchContext } from '../../soup/search';
import { searchFiltersSchema } from '../core/search-filters';
import {
  type SearchOperatorFilters,
  type SearchOperatorLookup,
  searchNameMatchIndexes,
  searchOperatorFilters,
  searchOperatorKnownNames,
  searchOperatorQuery,
  searchOperatorTagFilterTrees,
  searchResultIndexes,
  searchServiceText,
  withSearchOperatorQuery,
} from '../core/search-operator-filters';
import {
  leavesOutRow,
  type SearchOperatorBinding,
  searchQueryParts,
} from '../core/search-operators';
import { compileSearchQuery } from '../core/search-query';
import {
  bothGraphqlFilterTrees,
  compileGraphqlFilterTrees,
  queryStateFrom,
  soupInputFromTrees,
} from '../filters/filter-store';
import { createSearchResultFilter } from '../filters/search-results';
import { buildSoupSearchRequest } from './search-request';

/**
 * The base query every search starts from, before its operators. Read at each
 * request: the Search preset follows flags that may load later.
 */
export const searchBase = () =>
  queryStateFrom(compileSearchQuery(searchFiltersSchema.parse({})));

/**
 * What embedded search browses while it has no word for the search service:
 * every searchable item, narrowed by the operators typed alone.
 */
export function embeddedSearchBrowseInput(
  operators: SearchOperatorFilters | undefined,
  statusCategories?: TaskStatusCategories
): SoupInitialInput {
  // As the Search view's feed does, the operators' query joins the base before
  // compiling: a compiled base shuts every type it names no id for (calendar
  // events), and joined after compiling, no operator could open them again.
  const base = searchBase();
  const trees = operators
    ? bothGraphqlFilterTrees(
        compileGraphqlFilterTrees(
          withSearchOperatorQuery(base, searchOperatorQuery(operators)),
          statusCategories
        ),
        searchOperatorTagFilterTrees(operators)
      )
    : compileGraphqlFilterTrees(base, statusCategories);
  return soupInputFromTrees(trees, {
    limit: 25,
    sort: { method: 'UPDATED_AT' },
  }).initial;
}

/**
 * The same global-search requests and filtered browsing as the Search view,
 * without split-view state: the text, with its bindings, is the whole search.
 */
export function createEmbeddedSearchSource(options: {
  text: Accessor<string>;
  /** What the text's tokens stand for, by id. */
  bindings: Accessor<readonly SearchOperatorBinding[]>;
  enabled: Accessor<boolean>;
  /** What typed operator names reach; operators alone list with it. */
  operatorLookup: Accessor<SearchOperatorLookup>;
  /** The viewer, whose channels a minus word holding `@` leaves out by
   * another member's address, as the service does. */
  viewerId?: Accessor<string | undefined>;
}) {
  // Typed operators beside a word go to the search service, which reads
  // them; operators alone, which it refuses, browse with the filters they set.
  const parts = createMemo(() =>
    searchQueryParts(
      options.text(),
      options.bindings(),
      undefined,
      searchOperatorKnownNames(options.operatorLookup())
    )
  );
  const operatorFilters = createMemo(() =>
    parts().read.operators > 0
      ? searchOperatorFilters(parts().read, options.operatorLookup())
      : undefined
  );
  const serviceText = () =>
    searchServiceText(parts(), options.operatorLookup());
  // The feed can't tell messages or calls by sender, so a sender the service
  // isn't asked about (its operators conflict) waits for a word.
  const needsKeywords = () =>
    !serviceText().trim() &&
    parts().read.groups.some((group) => group.name === 'from');
  const enabled = () => options.enabled() && !needsKeywords();
  // A name the operators give is still loading: the list waits for it.
  const namesPending = () => operatorFilters()?.namesPending === true;
  // Bound tokens are left out of the service's text and go with the request
  // as filters by id, which it joins with the operators it reads.
  const requestQuery = () => {
    const bound = parts().bound;
    if (bound.groups.length === 0) return searchBase();
    return withSearchOperatorQuery(
      searchBase(),
      searchOperatorQuery(
        searchOperatorFilters(bound, options.operatorLookup())
      )
    );
  };
  const filtered = () => parts().nameText === '';
  const browsing = () => serviceText().trim().length === 0;
  // The types `type:` and the other operators leave are alternatives. The
  // service resolved every name for its results; the lookup's names narrow
  // only the browsed rows.
  const indexes = () =>
    browsing() ? operatorFilters()?.indexes : searchResultIndexes(parts().read);
  const matchesIn = (
    kinds: readonly Parameters<typeof createSearchResultFilter>[0][] = []
  ) => {
    const base = searchBase();
    const searchable = createSearchResultFilter('all', base);
    const inOperatorTypes = kinds.map((kind) =>
      createSearchResultFilter(kind, base)
    );
    const leftOut = parts().leftOutWords;
    const viewerId = options.viewerId?.();
    return (entity: EntityData) =>
      searchable(entity) &&
      !leavesOutRow(entity, leftOut, viewerId) &&
      (inOperatorTypes.length === 0 ||
        inOperatorTypes.some((matchesType) => matchesType(entity)));
  };
  const matches = createMemo(() => matchesIn(indexes()));
  // Names matched here meet the file types `type:` names, as the service's
  // results and the feed's rows already do.
  const matchesByName = createMemo(() =>
    matchesIn(searchNameMatchIndexes(parts().read, indexes()))
  );
  const entityPool = useOptionalSearchContext()?.entityPool(
    () => enabled() && !filtered() && Boolean(parts().nameText.trim())
  );
  const search = createSearchState({
    surface: () => 'universal-input',
    text: serviceText,
    nameText: () => parts().nameText,
    enabled,
    disableLocalSearch: filtered,
    localPool: () =>
      entityPool?.().filter((entry) => matchesByName()(entry.data)) ?? [],
    buildRequest: (search) => {
      const request = buildSoupSearchRequest(
        requestQuery(),
        search,
        options.operatorLookup().taskStatusCategories
      );
      return { ...request, params: { page_size: 25 } };
    },
  });
  const browse = useSoupItemsQuery(
    () =>
      embeddedSearchBrowseInput(
        operatorFilters(),
        options.operatorLookup().taskStatusCategories
      ),
    () => ({
      enabled: enabled() && browsing() && !namesPending(),
      keepPreviousData: false,
    })
  );
  // A service that wants a word for the operators (one from before a sender
  // could list alone) reads as waiting for one, not as a failed search.
  const wantsAWord = () => searchWantsAWord(search.searchQuery.error);
  return {
    needsKeywords: () => needsKeywords() || wantsAWord(),
    items: () =>
      !enabled()
        ? []
        : browsing()
          ? queryReadyGate(browse) && !browse.isPlaceholderData
            ? operatorFilters()?.matchesNothing || namesPending()
              ? []
              : browse.data.entities.filter(matches())
            : []
          : search.data().filter(matches()),
    loading: () =>
      enabled() &&
      (browsing()
        ? browse.isPending || browse.isFetching || namesPending()
        : search.isLoading()),
    error: () =>
      !enabled() || wantsAWord()
        ? undefined
        : browsing()
          ? browse.error?.message
          : search.error()?.message,
    hasMore: () =>
      enabled() && (browsing() ? browse.hasNextPage : search.hasNextPage()),
    loadingMore: () =>
      browsing() ? browse.isFetchingNextPage : search.isFetchingNextPage(),
    loadMore: async () => {
      if (browsing()) await browse.fetchNextPage();
      else await search.fetchNextPage();
    },
  };
}
