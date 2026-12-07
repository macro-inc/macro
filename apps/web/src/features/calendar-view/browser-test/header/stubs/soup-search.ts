export * from '../../../../../lib/queries/soup/search';

/** A search that has found nothing: the header's cases check Search's field, not its rows. */
export function useSearchSoupQuery() {
  return {
    data: [],
    isPending: false,
    isFetching: false,
    isFetchingNextPage: false,
    isError: false,
  };
}
