import {
  type SearchOperatorFilters,
  type SearchOperatorLookup,
  searchOperatorFilters,
  searchOperatorKnownNames,
  searchOperatorQuery,
  searchOperatorTagFilterTrees,
  searchResultIndexes,
  searchServiceText,
  withSearchOperatorQuery,
} from '@app/features/next-soup/core/search-operator-filters';
import {
  type SearchOperatorBinding,
  searchQueryParts,
} from '@app/features/next-soup/core/search-operators';
import {
  type SearchWait,
  searchWaitReason,
} from '@app/features/next-soup/core/search-unmatched';
import {
  bothGraphqlFilterTrees,
  compileGraphqlFilterTrees,
  type QueryState,
  queryStateFrom,
  soupInputFromTrees,
} from '@app/features/next-soup/filters/filter-store';
import { createSearchResultFilter } from '@app/features/next-soup/filters/search-results';
import { buildSoupSearchRequest } from '@app/features/next-soup/queries/search-request';
import { getViewPreset } from '@app/features/next-soup/sidebar/soup-filter-presets';
import { createSearchState } from '@app/features/soup/search';
import type { EntityData } from '@entity';
import type { TaskStatusCategories } from '@property/utils/task-status';
import { queryReadyGate } from '@queries/gate';
import { useSoupItemsQuery } from '@queries/soup/items';
import { searchWantsAWord } from '@queries/soup/search-refusal';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import { type Accessor, createMemo } from 'solid-js';
import { getCategorySearchFilters } from '../category-search-filters';
import type { EntitySearchCategory } from './entity-search';

/**
 * The phone's full-text search without typed search: the field's text as
 * typed, in the category its pills picked. It never reads saved view facets
 * or mailbox selections.
 */
export function createMobileCategoryFullTextSearch(
  text: Accessor<string>,
  category: Accessor<EntitySearchCategory>
) {
  const search = createSearchState({
    surface: () => 'mobile_search',
    text,
    disableLocalSearch: () => true,
    enabled: () => category() !== 'projects' && !!text().trim(),
    buildRequest: (search) =>
      buildSoupSearchRequest(
        queryStateFrom(
          getCategorySearchFilters(category())?.filters ??
            getViewPreset('search')?.filters ??
            {}
        ),
        search
      ),
  });
  // The service reads a minus and operators in the text too, and refuses
  // them alone for want of a word: that waits, as in the Search view.
  const refused = () => searchWantsAWord(search.searchQuery.error);
  return {
    data: search.data,
    isSettling: () =>
      search.isSettling() ||
      (search.searchQuery.isEnabled && search.searchQuery.isPending),
    error: () => (refused() ? undefined : search.error()),
    waits: (): SearchWait | undefined =>
      refused() ? searchWaitReason(text(), []) : undefined,
    refetch: search.refetch,
    hasNextPage: search.hasNextPage,
    isFetchingNextPage: search.isFetchingNextPage,
    fetchNextPage: search.fetchNextPage,
  };
}

/** The Search view's query. Read at each request: the preset follows flags
 * that may load later. */
export const mobileSearchQuery = () =>
  queryStateFrom(getViewPreset('search')?.filters ?? {});

/**
 * What phone search lists through the feed for operators typed alone: the
 * Search view's query, narrowed by them.
 */
export function mobileSearchBrowseInput(
  query: QueryState,
  operators: SearchOperatorFilters | undefined,
  statusCategories?: TaskStatusCategories
): SoupInitialInput {
  const trees = operators
    ? bothGraphqlFilterTrees(
        compileGraphqlFilterTrees(
          withSearchOperatorQuery(query, searchOperatorQuery(operators)),
          statusCategories
        ),
        searchOperatorTagFilterTrees(operators)
      )
    : compileGraphqlFilterTrees(query, statusCategories);
  return soupInputFromTrees(trees, {
    limit: 25,
    sort: { method: 'UPDATED_AT' },
  }).initial;
}

/**
 * The phone's full-text search of its field: typed operators beside a word
 * go to the search service, which reads them; operators alone, which it
 * refuses, list through the feed with the filters they set, as the Search
 * view does. It never reads saved view facets or mailbox selections.
 */
export function createMobileFullTextSearch(
  text: Accessor<string>,
  operatorLookup: Accessor<SearchOperatorLookup>,
  bindings: Accessor<readonly SearchOperatorBinding[]> = () => []
) {
  const parts = createMemo(() =>
    searchQueryParts(
      text(),
      bindings(),
      undefined,
      searchOperatorKnownNames(operatorLookup())
    )
  );
  const operatorFilters = createMemo(() =>
    parts().read.operators > 0
      ? searchOperatorFilters(parts().read, operatorLookup())
      : undefined
  );
  const query = mobileSearchQuery;
  // Bound tokens are left out of the service's text and go with the request
  // as filters by id, which it joins with the operators it reads.
  const requestQuery = () => {
    const bound = parts().bound;
    if (bound.groups.length === 0) return query();
    return withSearchOperatorQuery(
      query(),
      searchOperatorQuery(searchOperatorFilters(bound, operatorLookup()))
    );
  };
  const readText = () => searchServiceText(parts(), operatorLookup());
  // Words a minus leaves out need a word beside them, so until one is typed
  // nothing goes to the service, as in the Search view.
  const serviceText = () => (parts().waitsForWord ? '' : readText());
  const search = createSearchState({
    surface: () => 'mobile_search',
    text: serviceText,
    disableLocalSearch: () => true,
    enabled: () => !!serviceText().trim(),
    buildRequest: (search) =>
      buildSoupSearchRequest(
        requestQuery(),
        search,
        operatorLookup().taskStatusCategories
      ),
  });
  // The feed can't tell messages or calls by sender, so a sender the service
  // isn't asked about lists nothing rather than every channel.
  const needsWord = () =>
    parts().read.groups.some((group) => group.name === 'from');
  const browsing = () =>
    !readText().trim() && operatorFilters() !== undefined && !needsWord();
  // A name the operators give is still loading: the list waits for it.
  const namesPending = () => operatorFilters()?.namesPending === true;
  // Operators that match nothing list nothing, as in the Search view, rather
  // than reading the whole feed to drop every row.
  const matchesNothing = () => operatorFilters()?.matchesNothing === true;
  const browse = useSoupItemsQuery(
    () =>
      mobileSearchBrowseInput(
        query(),
        operatorFilters(),
        operatorLookup().taskStatusCategories
      ),
    () => ({
      enabled: browsing() && !namesPending() && !matchesNothing(),
      keepPreviousData: false,
    })
  );
  // The types `type:` and the other operators leave are alternatives. The
  // service resolved every name for its results; the lookup's names narrow
  // only the browsed rows.
  const matches = createMemo(() => {
    const preset = query();
    const indexes = browsing()
      ? operatorFilters()?.indexes
      : searchResultIndexes(parts().read);
    const inTypes = (indexes ?? []).map((index) =>
      createSearchResultFilter(index, preset)
    );
    return (entity: EntityData) =>
      inTypes.length === 0 ||
      inTypes.some((matchesType) => matchesType(entity));
  });
  const browsed = () =>
    queryReadyGate(browse) &&
    !browse.isPlaceholderData &&
    !operatorFilters()?.matchesNothing &&
    !namesPending()
      ? browse.data.entities
      : [];
  const refused = () => searchWantsAWord(search.searchQuery.error);
  // Typed text that gives nothing to send or list searches for nothing yet,
  // nor does a search the service refused for want of a word; the Search
  // view's rule says why.
  const waits = (): SearchWait | undefined => {
    if (!text().trim() || browsing()) return undefined;
    if (serviceText().trim() && !refused()) return undefined;
    return searchWaitReason(text(), bindings(), operatorLookup());
  };
  return {
    data: () => (browsing() ? browsed() : search.data()).filter(matches()),
    isSettling: () =>
      // A refetch keeps the rows already listed; only a first page settles.
      browsing()
        ? (browse.isPending && !matchesNothing()) || namesPending()
        : search.isSettling() ||
          (search.searchQuery.isEnabled && search.searchQuery.isPending),
    error: () =>
      browsing()
        ? browse.error instanceof Error
          ? browse.error
          : undefined
        : // A service that wants a word for the operators lists nothing
          // rather than failing.
          refused()
          ? undefined
          : search.error(),
    waits,
    refetch: () => (browsing() ? browse.refetch() : search.refetch()),
    hasNextPage: () =>
      browsing()
        ? !matchesNothing() && (browse.hasNextPage ?? false)
        : search.hasNextPage(),
    isFetchingNextPage: () =>
      browsing() ? browse.isFetchingNextPage : search.isFetchingNextPage(),
    fetchNextPage: () =>
      browsing() ? browse.fetchNextPage() : search.fetchNextPage(),
  };
}
