import {
  compileGraphqlFilterTrees,
  defineQueryFilters,
  queryStateFrom,
  soupInputFromTrees,
} from '@app/features/next-soup/filters/filter-store';
import { literalTree } from '@queries/soup/graphql/filter-ast';
import type { Favorite } from '@service-storage/generated/schemas/favorite';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import { match } from 'ts-pattern';

type FavoriteRef = Pick<Favorite, 'entityId' | 'entityType'>;

/** The filter-store fields that select the favorite's entity, if any do. */
export function favoriteEntityFields(favorite: FavoriteRef) {
  const { entityId, entityType } = favorite;
  return match(entityType)
    .with('document', () => ({ documentId: [entityId] }))
    .with('project', () => ({ folderId: [entityId] }))
    .with('foreign_entity', () => ({ foreignEntityRecordId: [entityId] }))
    .otherwise(() => undefined);
}

const favoriteState = (favorite: FavoriteRef) =>
  queryStateFrom(
    defineQueryFilters({ include: favoriteEntityFields(favorite) })
  );

/** The one-row Soup read of a favorite's entity. */
export function favoriteUnreadSoupInput(
  favorite: FavoriteRef
): SoupInitialInput {
  const trees = compileGraphqlFilterTrees(favoriteState(favorite));
  // folderId selects children; a favorite targets the folder itself.
  if (favorite.entityType === 'project') {
    trees.pf = literalTree({ projectIdSelf: favorite.entityId });
  }
  return soupInputFromTrees(trees, {
    limit: 1,
    sort: { method: 'UPDATED_AT' },
  }).initial;
}
