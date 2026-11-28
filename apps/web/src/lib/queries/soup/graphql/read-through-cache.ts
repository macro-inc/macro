import type { TraceContext } from '@macro-inc/observability';
import { createRequest, type DocumentInput } from '@urql/core';
import { filter, pipe } from 'wonka';
import { firstOrAborted, untilAborted } from '../../../core/util/abort-signal';
import { normalizedCacheResultMetadata } from '../../../graphql-cache/exchange/normalized-cache-exchange';
import type {
  ChannelListSoupQuery,
  SoupPreviewPageQuery,
  SoupQuery,
  SoupQueryVariables,
} from '../../../service-clients/service-storage/graphql/generated/graphql';
import { getGraphqlSoupClient } from '../../../service-clients/service-storage/graphql-soup';
import { TRACE_PARENT_CONTEXT_KEY } from '../../../urql-solid/trace-parent-exchange';
import { type FirstPageInput, inputForCursor } from './by-id-read';
import { crmExternalWriteTypes } from './external-write-scope';
import { soupItemKey } from './reconciliation';

type SoupPageQuery = SoupQuery | ChannelListSoupQuery | SoupPreviewPageQuery;

/** A catch-up page that answered but left the cache without its records. */
export class CatchUpReadError extends Error {
  constructor(
    readonly reason: /** The query ended without an answer. */
      | 'ended'
      /** The answer bypassed the cache. */
      | 'not-cached'
      /** The cache refused the write: an owner change, an older generation. */
      | 'not-written'
  ) {
    super(`Soup catch-up page ${reason}`);
    this.name = 'CatchUpReadError';
  }
}

/**
 * Reads up to `pages` pages of `input` through the cache client, in `trace`,
 * and resolves once the cache has written every page it read: with the keys
 * of the records the server returned, or undefined if the server had more
 * pages than that, so its records say nothing of the ones it left out. An
 * abort rejects with the signal's reason; a page that fails, or that the
 * cache did not write, rejects with why.
 */
export async function readPagesThroughCache({
  document,
  input,
  pages,
  signal,
  trace,
}: {
  document: DocumentInput<SoupPageQuery, SoupQueryVariables>;
  input: FirstPageInput;
  pages: number;
  signal: AbortSignal;
  trace: TraceContext;
}): Promise<readonly string[] | undefined> {
  const client = getGraphqlSoupClient();
  const returned: string[] = [];
  let cursor: string | null = null;
  for (let page = 0; page < pages; page += 1) {
    const variables: SoupQueryVariables = {
      input: inputForCursor(input, cursor),
    };
    const settled = await firstOrAborted(
      pipe(
        client.executeQuery(
          createRequest<SoupPageQuery, SoupQueryVariables>(document, variables),
          {
            requestPolicy: 'network-only',
            externalCacheWriteTypes: crmExternalWriteTypes(
              input.initial.filters
            ),
            [TRACE_PARENT_CONTEXT_KEY]: trace,
          }
        ),
        // The answer, as urql's own toPromise takes it.
        filter((result) => !result.stale && !result.hasNext)
      ),
      signal
    );
    if (settled.kind === 'aborted') {
      signal.throwIfAborted();
      return returned;
    }
    if (settled.kind === 'ended') throw new CatchUpReadError('ended');
    const { error, data } = settled.value;
    if (error) throw error;
    // A network answer publishes before the cache writes it, and the cache
    // keeps the records only once it has: a write it refused (an owner
    // change, an older generation) acknowledges no revision.
    const metadata = normalizedCacheResultMetadata(settled.value);
    if (metadata?.source !== 'live-network')
      throw new CatchUpReadError('not-cached');
    const revision = metadata.persistence
      ? await untilAborted(metadata.persistence, signal)
      : metadata.revision;
    // An abort can land after the write acknowledged but before this resumes.
    signal.throwIfAborted();
    if (revision === undefined) throw new CatchUpReadError('not-written');
    for (const item of data?.user?.soup?.items ?? [])
      returned.push(soupItemKey(item));
    cursor = data?.user?.soup?.nextCursor ?? null;
    if (cursor === null) return returned;
  }
  return undefined;
}
