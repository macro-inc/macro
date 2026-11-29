import {
  type SoupInput as GraphqlSoupInput,
  SoupPreviewPageDocument,
} from '@service-storage/graphql/generated/graphql';
import {
  type FetchGraphqlSoupOptions,
  fetchGraphqlSoupRecords,
  type GraphqlSoupRecordsPage,
} from '@service-storage/graphql-soup-fetch';
import {
  buildGraphqlEntitiesSoupInput,
  type SoupEntityRef,
} from './entity-input';

/**
 * Reads one page of a Soup list over GraphQL, for imperative callers (exports,
 * preview batches). Reactive lists use `useSoupAstItemsQuery`. Map each record
 * with `graphqlSoupEntity`. Rows come without their notifications, which these
 * readers never show.
 */
export async function fetchGraphqlSoupPage(
  input: GraphqlSoupInput,
  options: FetchGraphqlSoupOptions = {}
): Promise<GraphqlSoupRecordsPage> {
  return await fetchGraphqlSoupRecords(
    SoupPreviewPageDocument,
    { input },
    options
  );
}

/**
 * Reads exactly `entities` over GraphQL. An entity missing from the page is
 * one the viewer cannot see.
 */
export async function fetchGraphqlSoupEntities(
  entities: readonly SoupEntityRef[],
  options: FetchGraphqlSoupOptions = {}
): Promise<GraphqlSoupRecordsPage> {
  const input = buildGraphqlEntitiesSoupInput(entities);
  if (!input) return { items: [], nextCursor: null };
  return await fetchGraphqlSoupPage(input, options);
}
