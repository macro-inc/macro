// The people pickers here list the teammates they are given, and the
// description's mention menu finds nothing, so the app-wide lists are empty.
export function useQuickAccess() {
  return {
    isLoading: () => false,
    usesRecordSelection: () => false,
    usesSearchProjection: () => false,
    interactionForUser: () => undefined,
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
