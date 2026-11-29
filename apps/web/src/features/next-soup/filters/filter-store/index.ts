export { defineQueryFilters, queryStateFrom } from './compile';
export {
  bothGraphqlFilterTrees,
  compileGraphqlFilters,
  compileGraphqlFilterTrees,
  type GraphqlFilterTrees,
  graphqlFiltersFromTrees,
  groupedSoupInputFromTrees,
  type SoupInputOptions,
  soupContinuationInput,
  soupInputFromQuery,
  soupInputFromTrees,
} from './compile-graphql';
export type {
  DocumentFieldFilters,
  DocumentFilterClause,
  DocumentFilterExpression,
  PropertyFilter,
  Query,
  QueryState,
} from './types';

export const NIL_UUID = '00000000-0000-0000-0000-000000000000';
