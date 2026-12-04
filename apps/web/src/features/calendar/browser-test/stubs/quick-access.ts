// The people pickers here list the teammates they are given, so the
// app-wide recent people list is empty.
export function useQuickAccess() {
  return {
    useList: () => ({
      items: () => [],
      isLoading: () => false,
      isSearching: () => false,
      isLoadingMore: () => false,
      hasMore: () => false,
      error: () => undefined,
      windowKey: () => undefined,
      loadMore: async () => {},
    }),
  };
}
