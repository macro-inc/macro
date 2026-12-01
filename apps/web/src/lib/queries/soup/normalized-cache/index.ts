export { groupedCacheVersion } from './grouped-operations';
export { initSoupNormalizer } from './normalizer';
export {
  bumpSoupEntityNotifiedAt,
  bumpSoupEntityTouchedAt,
  dropSearchEntities,
  getSoupEntityById,
  hasSoupEntity,
  hydrateSoupEntity,
  invalidateAllSoup,
  invalidateSoupEntity,
  invalidateSoupQueriesReferencing,
  optimisticUpdateSoupEntity,
  optimisticUpdateSoupItemUpdatedAt,
  optimisticUpdateSoupItemViewedAt,
  refetchSoupEntity,
  removeSearchEntities,
  removeSoupEntities,
  removeSoupEntitiesFromQueriesReferencing,
  restoreSoupEntityToDoneFilteredQueries,
} from './operations';
export type {
  SoupEntityTag,
  SoupTransaction,
} from './types';
