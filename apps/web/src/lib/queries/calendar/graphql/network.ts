import { firstOrAborted } from '@core/util/abort-signal';
import { ThrownResultError } from '@core/util/result';
import { statusError } from '@core/util/safeFetch';
import {
  HYDRATE_ONLY_CONTEXT_KEY,
  normalizedCacheResultMetadata,
} from '@graphql-cache/exchange/normalized-cache-exchange';
import {
  getGraphqlSoupClient,
  getGraphqlSoupNetworkClient,
} from '@service-storage/graphql-soup';
import {
  type AnyVariables,
  CombinedError,
  type DocumentInput,
  type OperationResult,
} from '@urql/core';
import { filter, pipe, type Source } from 'wonka';

/**
 * The first settled answer of an urql query, ending its request once `signal`
 * aborts: urql replaces a `fetchOptions` signal with its own, so passing one
 * there would not. An already aborted `signal` sends nothing.
 */
async function settledOrAborted<Data, Variables extends AnyVariables>(
  query: () => Source<OperationResult<Data, Variables>>,
  signal: AbortSignal | undefined
): Promise<OperationResult<Data, Variables>> {
  signal?.throwIfAborted();
  const settled = await firstOrAborted(
    pipe(
      query(),
      filter((result) => !result.stale && !result.hasNext)
    ),
    signal
  );
  if (settled.kind !== 'value') {
    signal?.throwIfAborted();
    throw new Error('Calendar query ended without an answer');
  }
  return settled.value;
}

/**
 * Runs a network query and resolves only once its response is in the cache,
 * so a following coverage or delta commit never precedes the records it
 * describes. A response the cache cannot confirm rejects instead, with
 * `uncachedError`'s error when given, which can carry the answer. With
 * `endOnAbort`, aborting `signal` ends the request, so a response not yet in
 * writes nothing.
 */
export async function fetchCached<Data, Variables extends AnyVariables>(
  document: DocumentInput<Data, Variables>,
  variables: Variables,
  options: {
    hydrateOnly?: boolean;
    signal?: AbortSignal;
    endOnAbort?: boolean;
    uncachedError?: (data: Data) => Error;
  } = {}
): Promise<Data> {
  const query = () =>
    getGraphqlSoupClient().query(document, variables, {
      requestPolicy: 'network-only',
      ...(options.hydrateOnly ? { [HYDRATE_ONLY_CONTEXT_KEY]: true } : {}),
      ...(options.signal ? { fetchOptions: { signal: options.signal } } : {}),
    });
  const result = options.endOnAbort
    ? await settledOrAborted(query, options.signal)
    : await query().toPromise();
  if (result.error) throw result.error;
  if (!result.data) throw new Error('Calendar query returned no data');
  const metadata = normalizedCacheResultMetadata(result);
  // Hydration writes before publishing and reports its revision; a foreground
  // response publishes first and acknowledges its write later.
  const revision =
    metadata?.source !== 'live-network'
      ? undefined
      : metadata.persistence
        ? await metadata.persistence
        : metadata.revision;
  if (revision === undefined) {
    throw (
      options.uncachedError?.(result.data) ??
      new Error('Calendar query response could not be cached')
    );
  }
  return result.data;
}

/**
 * Runs a network query outside the cache: the fetch-only client writes
 * nothing, so a read the cache could not answer never changes what it holds.
 * Aborting the signal tears the request down, which cancels its fetch; urql
 * replaces a `fetchOptions` signal with its own, so passing one there would
 * not. A signal aborted once the answer is in still rejects: the caller has
 * moved on. A refusal (HTTP 401 or 403, or a GraphQL error coded
 * `UNAUTHORIZED` or `FORBIDDEN` on any status) rejects with the code a REST
 * read gave it, which the query client does not retry.
 */
export async function fetchUncached<Data, Variables extends AnyVariables>(
  document: DocumentInput<Data, Variables>,
  variables: Variables,
  signal?: AbortSignal
): Promise<Data> {
  const { error, data } = await settledOrAborted(
    () =>
      getGraphqlSoupNetworkClient().query(document, variables, {
        requestPolicy: 'network-only',
      }),
    signal
  );
  signal?.throwIfAborted();
  if (error) throw accessRefusal(error) ?? error;
  if (!data) throw new Error('Calendar query returned no data');
  return data;
}

/** The HTTP status a refusal stands for: its own, or the one its GraphQL code names. */
function refusalStatus(error: Error): 401 | 403 | undefined {
  if (!(error instanceof CombinedError)) return undefined;
  const status = error.response?.status;
  if (status === 401 || status === 403) return status;
  // Only a string code names a refusal; anything else is an uncoded failure.
  const codes = error.graphQLErrors.flatMap(({ extensions }) =>
    typeof extensions.code === 'string' ? [extensions.code] : []
  );
  if (codes.includes('UNAUTHORIZED')) return 401;
  if (codes.includes('FORBIDDEN')) return 403;
  return undefined;
}

function accessRefusal(error: Error): ThrownResultError | undefined {
  const status = refusalStatus(error);
  return status ? new ThrownResultError([statusError(status)]) : undefined;
}
