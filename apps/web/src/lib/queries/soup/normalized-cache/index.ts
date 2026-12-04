export {
  bumpSoupEntityNotifiedAt,
  bumpSoupEntityTouchedAt,
  dropSearchEntities,
  dropSearchEntitiesNowAndWhenLoaded,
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
