import {
  compileGraphqlFilterTrees,
  compileToAst,
  defineQueryFilters,
  graphqlFiltersFromTrees,
  queryStateFrom,
} from '@app/features/next-soup/filters/filter-store';
import type { InitiativeEntity } from '@entity';
import { queryReadyGate } from '@queries/gate';
import { literalTree, mapEmailView } from '@queries/soup/graphql/filter-ast';
import {
  QUICK_ACCESS_FEED_OPTIONS,
  type SoupAstItemsQueryArgs,
  useSoupAstItemsQuery,
} from '@queries/soup/items';
import type { SoupInitialInput } from '@service-storage/graphql/generated/graphql';
import { createMemo } from 'solid-js';

const STALE_TIME = 5 * 60 * 1000;

/**
 * Initiatives only, recently opened first. Initiatives are opt-in server-side
 * and have no filter field, so the include literal is written directly.
 */
export const QUICK_ACCESS_INITIATIVES_ARGS: SoupAstItemsQueryArgs = {
  params: { limit: 500, sort_method: 'viewed_updated' },
  body: {
    ...compileToAst(queryStateFrom(defineQueryFilters({}))),
    if: { l: 'inc' },
  },
};

/**
 * `QUICK_ACCESS_INITIATIVES_ARGS` as the GraphQL Soup input, compiled once
 * when the module loads.
 */
export const QUICK_ACCESS_INITIATIVES_SOUP_INPUT: {
  initial: SoupInitialInput;
} = (() => {
  const state = queryStateFrom(defineQueryFilters({}));
  const trees = compileGraphqlFilterTrees(state);
  trees.if = literalTree({ include: true });
  return {
    initial: {
      limit: 500,
      expand: true,
      sortMethod: 'VIEWED_UPDATED',
      emailView: mapEmailView(state.emailView || undefined),
      filters: graphqlFiltersFromTrees(trees),
    },
  };
})();

/**
 * Quick Access feed of the task projects (initiatives) the user can access.
 *
 * Projects never appear in history, so this is the only source feeding the
 * `'initiative'` bucket — mention menus and entity pickers list them like any
 * other entity.
 */
export function useQuickAccessInitiativesQuery() {
  const query = useSoupAstItemsQuery(
    () => QUICK_ACCESS_INITIATIVES_ARGS,
    () => ({ ...QUICK_ACCESS_FEED_OPTIONS, staleTime: STALE_TIME })
  );

  const initiatives = createMemo<InitiativeEntity[]>(() =>
    queryReadyGate(query)
      ? query.data.entities.filter(
          (entity): entity is InitiativeEntity => entity.type === 'initiative'
        )
      : []
  );

  return { query, initiatives };
}
