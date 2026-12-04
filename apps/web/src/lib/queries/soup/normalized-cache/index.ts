export {
  bumpSoupEntityNotifiedAt,
  bumpSoupEntityTouchedAt,
  dropSearchEntities,
  dropSearchEntitiesNowAndWhenLoaded,
  hideSearchEntities,
  invalidateAllSoup,
  invalidateSoupQueriesReferencing,
  optimisticUpdateSoupItemViewedAt,
  refetchSoupEntity,
  removeSearchEntities,
  type SoupEntityWrite,
  searchEntityRestorePoint,
} from './operations';
export type {
  SoupEntityTag,
  SoupTransaction,
} from './types';
