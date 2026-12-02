import type { TaskStatusCategories } from '@property/utils/task-status';
import type { GroupByField } from '@queries/soup/grouped/types';
import type { SoupItemsInput } from '@queries/soup/items';
import type { GraphqlSimpleSortMethod } from '@service-storage/graphql/generated/graphql';
import {
  type SearchOperatorFilters,
  searchOperatorTagFilterTrees,
} from '../core/search-operator-filters';
import {
  bothGraphqlFilterTrees,
  compileGraphqlFilterTrees,
  groupedSoupInputFromTrees,
  type QueryState,
  soupInputFromTrees,
} from '../filters/filter-store';
import type { SoupViewSortMethod } from '../sidebar/soup-filter-presets';

const GRAPHQL_SORT_METHODS: Record<
  SoupViewSortMethod,
  GraphqlSimpleSortMethod
> = {
  viewed_at: 'VIEWED_AT',
  created_at: 'CREATED_AT',
  updated_at: 'UPDATED_AT',
  viewed_updated: 'VIEWED_UPDATED',
  touched_by_me: 'TOUCHED_BY_ME',
  notified_at: 'NOTIFIED_AT',
  property: 'PROPERTY',
  name: 'NAME',
};

const DIRECTIONS = { asc: 'ASC', desc: 'DESC' } as const;

export type SoupViewInputOptions = {
  /** The view's filters, scoped to the view and its tab. */
  state: QueryState;
  taskStatusCategories?: TaskStatusCategories;
  /** Operators the Search view lists by themselves, whose tag groups join. */
  operators?: SearchOperatorFilters;
  limit: number;
  sortMethod: SoupViewSortMethod;
  /** Left out for the server's default, newest first. */
  sortDirection?: 'asc' | 'desc';
  /** The grouping the server reads; client groupings send none. */
  groupBy?: GroupByField;
};

/** A Soup view's list input: grouped when the server groups its rows. */
export function soupViewSoupInput(
  options: SoupViewInputOptions
): SoupItemsInput {
  const compiled = compileGraphqlFilterTrees(
    options.state,
    options.taskStatusCategories
  );
  const trees = options.operators
    ? bothGraphqlFilterTrees(
        compiled,
        searchOperatorTagFilterTrees(options.operators)
      )
    : compiled;
  const sort = {
    method: GRAPHQL_SORT_METHODS[options.sortMethod],
    direction: options.sortDirection && DIRECTIONS[options.sortDirection],
  };
  return options.groupBy
    ? groupedSoupInputFromTrees(trees, options.groupBy, {
        limit: options.limit,
        sort,
      })
    : soupInputFromTrees(trees, { limit: options.limit, sort }).initial;
}
