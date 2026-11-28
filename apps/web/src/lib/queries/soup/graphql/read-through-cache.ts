import type { TraceContext } from '@macro-inc/observability';
import { type Client, createRequest, type DocumentInput } from '@urql/core';
import { err, ok, okAsync, Result, ResultAsync } from 'neverthrow';
import { filter, pipe } from 'wonka';
import { firstOrAborted, untilAborted } from '../../../core/util/abort-signal';
import {
  type NormalizedCacheResultMetadata,
  normalizedCacheResultMetadata,
} from '../../../graphql-cache/exchange/normalized-cache-exchange';
import type { CacheRevision } from '../../../graphql-cache/protocol';
import type {
  ChannelListSoupQuery,
  SoupPreviewPageQuery,
  SoupQuery,
  SoupQueryVariables,
} from '../../../service-clients/service-storage/graphql/generated/graphql';
import {
  type GraphqlSoupItem,
  getGraphqlSoupClient,
} from '../../../service-clients/service-storage/graphql-soup';
import { TRACE_PARENT_CONTEXT_KEY } from '../../../urql-solid/trace-parent-exchange';
import { type FirstPageInput, inputForCursor } from './by-id-read';
import { crmExternalWriteTypes } from './external-write-scope';

type SoupPageQuery = SoupQuery | ChannelListSoupQuery | SoupPreviewPageQuery;

/** Why a catch-up read did not land. */
export type CatchUpReadFailure =
  /** Its signal aborted: a newer round, the read's end, or its deadline. */
  | { kind: 'aborted' }
  /** The query ended without an answer. */
  | { kind: 'ended' }
  /** The answer bypassed the cache. */
  | { kind: 'not-cached' }
  /** The cache did not keep the write: an owner change, an older generation. */
  | { kind: 'not-written' }
  /** The page failed. */
  | { kind: 'request'; error: Error };

/** A throw from the client, on asking or on subscribing to the answer. */
const toRequestFailure = (error: unknown): CatchUpReadFailure => ({
  kind: 'request',
  error: error instanceof Error ? error : new Error(String(error)),
});

type CatchUpRead = {
  document: DocumentInput<SoupPageQuery, SoupQueryVariables>;
  input: FirstPageInput;
  pages: number;
  signal: AbortSignal;
  trace: TraceContext;
};

/** What the cache says of a network answer it was asked to write. */
type NetworkAnswerMetadata = Extract<
  NormalizedCacheResultMetadata,
  { source: 'live-network' }
>;

/**
 * One page's records, the cursor to the next page, if any, and the revision
 * the cache kept them at.
 */
type CatchUpPage = {
  records: readonly GraphqlSoupItem[];
  cursor: string | null;
  revision: CacheRevision;
};

/**
 * The records a catch-up's server returned, and the latest revision the
 * cache kept them at: the cache's answers at that revision or later have
 * heard of them.
 */
export type CatchUpLanding = {
  records: readonly GraphqlSoupItem[];
  revision: CacheRevision;
};

const laterRevision = (
  current: CacheRevision | undefined,
  next: CacheRevision
): CacheRevision =>
  current !== undefined && BigInt(current) > BigInt(next) ? current : next;

/**
 * Reads up to `pages` pages of `input` through the cache client, in `trace`,
 * and lands once the cache has written every page it read: with the records
 * the server returned and the revision the cache kept the last of them at,
 * or undefined if the server had more pages than that, so its records say
 * nothing of the ones it left out. It fails with why a page did not land, an
 * abort included.
 */
export function readPagesThroughCache(
  read: CatchUpRead
): ResultAsync<CatchUpLanding | undefined, CatchUpReadFailure> {
  return new ResultAsync(readPages(read));
}

async function readPages(
  read: CatchUpRead
): Promise<Result<CatchUpLanding | undefined, CatchUpReadFailure>> {
  // Acquiring the client can throw too (no session to build it for).
  const client = Result.fromThrowable(getGraphqlSoupClient, toRequestFailure)();
  if (client.isErr()) return err(client.error);
  const returned: GraphqlSoupItem[] = [];
  let cursor: string | null = null;
  let revision: CacheRevision | undefined;
  for (let page = 0; page < read.pages; page += 1) {
    const landed = await readPage(client.value, read, cursor);
    if (landed.isErr()) return err(landed.error);
    returned.push(...landed.value.records);
    cursor = landed.value.cursor;
    revision = laterRevision(revision, landed.value.revision);
    if (cursor === null) return ok({ records: returned, revision });
  }
  return ok(undefined);
}

async function readPage(
  client: Client,
  { document, input, signal, trace }: CatchUpRead,
  cursor: string | null
): Promise<Result<CatchUpPage, CatchUpReadFailure>> {
  // A read retired before it asks sends nothing.
  if (signal.aborted) return err({ kind: 'aborted' });
  const variables: SoupQueryVariables = {
    input: inputForCursor(input, cursor),
  };
  const query = Result.fromThrowable(
    () =>
      client.executeQuery(
        createRequest<SoupPageQuery, SoupQueryVariables>(document, variables),
        {
          requestPolicy: 'network-only',
          externalCacheWriteTypes: crmExternalWriteTypes(input.initial.filters),
          [TRACE_PARENT_CONTEXT_KEY]: trace,
        }
      ),
    toRequestFailure
  )();
  if (query.isErr()) return err(query.error);
  // Subscribing runs the exchanges, which can throw too.
  const answer = await ResultAsync.fromThrowable(
    () =>
      firstOrAborted(
        pipe(
          query.value,
          // The answer, as urql's own toPromise takes it.
          filter((result) => !result.stale && !result.hasNext)
        ),
        signal
      ),
    toRequestFailure
  )();
  if (answer.isErr()) return err(answer.error);
  const settled = answer.value;
  if (settled.kind === 'aborted') return err({ kind: 'aborted' });
  if (settled.kind === 'ended') return err({ kind: 'ended' });
  const { error, data } = settled.value;
  if (error) return err({ kind: 'request', error });
  // A network answer publishes before the cache writes it, and the cache
  // keeps the records only once it has: a write it refused (an owner
  // change, an older generation) acknowledges no revision.
  const metadata = normalizedCacheResultMetadata(settled.value);
  if (metadata?.source !== 'live-network') return err({ kind: 'not-cached' });
  const revision = await persistedRevision(metadata, signal);
  if (revision.isErr()) return err(revision.error);
  // An abort can land after the write acknowledged but before this resumes.
  if (signal.aborted) return err({ kind: 'aborted' });
  if (revision.value === undefined) return err({ kind: 'not-written' });
  return ok({
    records: data?.user?.soup?.items ?? [],
    cursor: data?.user?.soup?.nextCursor ?? null,
    revision: revision.value,
  });
}

/** The revision the cache acknowledged once it kept the page. */
const persistedRevision = (
  metadata: NetworkAnswerMetadata,
  signal: AbortSignal
): ResultAsync<NetworkAnswerMetadata['revision'], CatchUpReadFailure> =>
  metadata.persistence
    ? ResultAsync.fromPromise(
        untilAborted(metadata.persistence, signal),
        (): CatchUpReadFailure =>
          // A cache that failed to keep it acknowledged nothing.
          signal.aborted ? { kind: 'aborted' } : { kind: 'not-written' }
      )
    : okAsync(metadata.revision);
