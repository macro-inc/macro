import { firstOrAborted } from '@core/util/abort-signal';
import { HYDRATE_ONLY_CONTEXT_KEY } from '@graphql-cache/exchange/normalized-cache-exchange';
import type { AnyVariables, DocumentInput, RequestPolicy } from '@urql/core';
import { filter, pipe } from 'wonka';
import type { SoupBackfillResult } from './graphql/generated/graphql';
import {
  type GraphqlSoupItem,
  getGraphqlCacheHost,
  getGraphqlSoupClient,
  graphqlCacheEnabled,
} from './graphql-soup';

export type FetchGraphqlSoupOptions = {
  signal?: AbortSignal;
  /** Defaults to true for normal foreground Soup reads. */
  allowOfflineFallback?: boolean;
  /** Overrides cache selection for callers such as durable backfills. */
  requestPolicy?: RequestPolicy;
};

type GraphqlSoupPageData = {
  user: {
    soup: {
      items: GraphqlSoupItem[];
      nextCursor: string | null;
    };
  };
};

/** One page of Soup records, as the query selected them. */
export type GraphqlSoupRecordsPage<Item = GraphqlSoupItem> = {
  items: Item[];
  nextCursor: string | null;
};

const recordsPage = <Data extends GraphqlSoupPageData>(
  data: Data
): GraphqlSoupRecordsPage<Data['user']['soup']['items'][number]> => ({
  items: data.user.soup.items,
  nextCursor: data.user.soup.nextCursor,
});

export type GraphqlSoupHydrationPage = {
  nextCursor: string | null;
  /** Explicit membership evidence returned by a complete-scope backfill query. */
  entityIds?: string[];
};

/**
 * Fetches and persists a Soup page while returning only fields not marked
 * `@cacheOnly`. The generated GraphQL response type is deliberately narrowed
 * to the directive-projected cursor shape at this boundary.
 */
export async function hydrateGraphqlSoup<
  Data extends GraphqlSoupPageData,
  Variables extends AnyVariables,
>(
  document: DocumentInput<Data, Variables>,
  variables: Variables,
  options: Pick<FetchGraphqlSoupOptions, 'signal'> = {}
): Promise<GraphqlSoupHydrationPage> {
  const client = getGraphqlSoupClient();
  if (!getGraphqlCacheHost()) {
    throw new Error('GraphQL cache hydration requires an active cache');
  }
  // An abort leaves the query's result source, which is what ends urql's
  // request: urql replaces a `fetchOptions.signal` with its own.
  const settled = await firstOrAborted(
    pipe(
      client.query<SoupBackfillResult, Variables>(
        document as DocumentInput<SoupBackfillResult, Variables>,
        variables,
        { requestPolicy: 'network-only', [HYDRATE_ONLY_CONTEXT_KEY]: true }
      ),
      // The answer, as urql's own toPromise takes it.
      filter((result) => !result.stale && !result.hasNext)
    ),
    options.signal
  );
  if (settled.kind === 'aborted') {
    options.signal?.throwIfAborted();
    throw new Error('GraphQL Soup hydration was cancelled');
  }
  if (settled.kind === 'ended')
    throw new Error('GraphQL Soup hydration ended without an answer');
  const result = settled.value;
  if (result.error) throw result.error;
  if (!result.data) {
    throw new Error('GraphQL Soup hydration returned no cursor projection');
  }
  const soup = result.data.user.soup as typeof result.data.user.soup & {
    scopeIds?: Array<{ id: string }>;
  };
  return {
    nextCursor: soup.nextCursor,
    ...(soup.scopeIds
      ? { entityIds: soup.scopeIds.map((item) => item.id) }
      : {}),
  };
}

/**
 * Executes any Soup-shaped query and returns its records, for imperative
 * readers that map them with `graphqlSoupEntity`.
 */
export async function fetchGraphqlSoupRecords<
  Data extends GraphqlSoupPageData,
  Variables extends AnyVariables,
>(
  document: DocumentInput<Data, Variables>,
  variables: Variables,
  options: FetchGraphqlSoupOptions = {}
): Promise<GraphqlSoupRecordsPage<Data['user']['soup']['items'][number]>> {
  const client = getGraphqlSoupClient();
  const useCache = graphqlCacheEnabled();
  const requestPolicy =
    options.requestPolicy ?? (useCache ? 'cache-and-network' : undefined);
  const result = await client
    .query<Data, Variables>(document, variables, {
      ...(requestPolicy ? { requestPolicy } : {}),
      ...(options.signal ? { fetchOptions: { signal: options.signal } } : {}),
    })
    .toPromise();

  if (result.error) {
    // Offline replay: a network failure falls back to the last cached page.
    if (
      options.allowOfflineFallback !== false &&
      useCache &&
      result.error.networkError
    ) {
      const cached = await client
        .query<Data, Variables>(document, variables, {
          requestPolicy: 'cache-only',
        })
        .toPromise();
      if (cached.data) return recordsPage(cached.data);
    }
    throw result.error;
  }

  if (!result.data) {
    throw new Error('GraphQL Soup query returned no data');
  }

  return recordsPage(result.data);
}
