export * from '../../../../../lib/queries/soup/search';

/** A search that has found nothing: the header's cases never type a query. */
export function useSearchSoupQuery() {
  return {
    data: [],
    isPending: false,
    isFetching: false,
    isFetchingNextPage: false,
    isError: false,
  };
}
