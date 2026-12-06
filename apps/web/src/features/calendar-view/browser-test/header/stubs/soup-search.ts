import { HEADER_FIXTURE } from '../fixture-state';

export * from '../../../../../lib/queries/soup/search';

/** A search whose rows the test sets (`setSearchResults`): none unless it does. */
export function useSearchSoupQuery() {
  return {
    get data() {
      return HEADER_FIXTURE.searchResults();
    },
    isPending: false,
    isFetching: false,
    isFetchingNextPage: false,
    isError: false,
  };
}
