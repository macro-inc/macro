export {
  bothTargetAsts,
  compileToAst,
  defineQueryFilters,
  queryStateFrom,
} from './compile';
export {
  bothGraphqlFilterTrees,
  compileGraphqlDocumentExpression,
  compileGraphqlFilters,
  compileGraphqlFilterTrees,
  type GraphqlFilterTrees,
  graphqlFiltersFromTrees,
  type SoupInputOptions,
  soupContinuationInput,
  soupInputFromQuery,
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
