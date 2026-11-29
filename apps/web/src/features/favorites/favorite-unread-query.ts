import {
  compileGraphqlFilterTrees,
  compileToAst,
  defineQueryFilters,
  graphqlFiltersFromTrees,
  queryStateFrom,
} from '@app/features/next-soup/filters/filter-store';
import { literalTree, mapEmailView } from '@queries/soup/graphql/filter-ast';
import type { SoupAstItemsQueryArgs } from '@queries/soup/items';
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

/** The one-row Soup read of a favorite's entity, as REST args. */
export function favoriteUnreadArgs(
  favorite: FavoriteRef
): SoupAstItemsQueryArgs {
  const body = compileToAst(favoriteState(favorite));
  // folderId selects children; a favorite targets the folder itself.
  if (favorite.entityType === 'project') {
    body.pf = { l: { pids: favorite.entityId } };
  }
  return { params: { limit: 1, sort_method: 'updated_at' }, body };
}

/** `favoriteUnreadArgs` as the GraphQL Soup input. */
export function favoriteUnreadSoupInput(favorite: FavoriteRef): {
  initial: SoupInitialInput;
} {
  const state = favoriteState(favorite);
  const trees = compileGraphqlFilterTrees(state);
  if (favorite.entityType === 'project') {
    trees.pf = literalTree({ projectIdSelf: favorite.entityId });
  }
  return {
    initial: {
      limit: 1,
      expand: true,
      sortMethod: 'UPDATED_AT',
      emailView: mapEmailView(state.emailView || undefined),
      filters: graphqlFiltersFromTrees(trees),
    },
  };
}
