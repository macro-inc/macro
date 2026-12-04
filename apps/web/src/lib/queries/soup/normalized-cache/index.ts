export {
  bumpSoupEntityNotifiedAt,
  bumpSoupEntityTouchedAt,
  dropSearchEntities,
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
