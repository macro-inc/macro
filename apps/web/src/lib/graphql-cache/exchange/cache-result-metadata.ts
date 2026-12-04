import type { OperationResult } from '@urql/core';
import {
  type CacheRevision,
  type ChannelCommitOutcome,
  isCacheRevision,
} from '../protocol';

/**
 * Where a result the normalized-cache exchange delivered came from. It lives
 * apart from the exchange so a reader (a query observer) can tell a cache
 * answer from a network one without loading the exchange.
 */
const NORMALIZED_CACHE_RESULT_METADATA_KEY = '__macroNormalizedCache';

/** Private authority metadata attached by the normalized-cache exchange. */
export type NormalizedCacheResultMetadata =
  | {
      source: 'live-network';
      /** Subscription or direct mutation effects (rows and deletions) finished
       * successfully in this cache generation. */
      cacheEffectsApplied?: boolean;
      revision?: CacheRevision;
      /** Local-only acknowledgement; never rejects or republishes response data. */
      persistence?: Promise<CacheRevision | undefined>;
      /**
       * When a query's request left for the network, in epoch milliseconds,
       * so the server read its answer after then.
       */
      requestedAt?: number;
      /**
       * What the context's channel commit did; undefined when nothing of it was
       * stored. Never rejects. Present whenever the context made a commit.
       */
      channelCommit?: Promise<ChannelCommitOutcome | undefined>;
    }
  | { source: 'normalized-cache-hit' }
  | { source: 'normalized-cache-patch' }
  | { source: 'affected-cache-reread' };

/** Reads normalized-cache authority metadata from an urql operation result. */
export function normalizedCacheResultMetadata(
  result: Pick<OperationResult, 'extensions'>
): NormalizedCacheResultMetadata | undefined {
  const metadata = result.extensions?.[NORMALIZED_CACHE_RESULT_METADATA_KEY];
  if (metadata === null || typeof metadata !== 'object') return;
  const source = (metadata as { source?: unknown }).source;
  if (
    source === 'normalized-cache-hit' ||
    source === 'affected-cache-reread' ||
    source === 'normalized-cache-patch'
  ) {
    return { source };
  }
  if (source !== 'live-network') return;
  const {
    revision,
    persistence,
    cacheEffectsApplied,
    requestedAt,
    channelCommit,
  } = metadata as {
    channelCommit?: unknown;
    cacheEffectsApplied?: unknown;
    revision?: unknown;
    persistence?: unknown;
    requestedAt?: unknown;
  };
  return {
    source,
    ...(typeof cacheEffectsApplied === 'boolean'
      ? { cacheEffectsApplied }
      : {}),
    ...(isCacheRevision(revision) ? { revision } : {}),
    ...(isThenable(persistence)
      ? { persistence: persistence as Promise<CacheRevision | undefined> }
      : {}),
    ...(typeof requestedAt === 'number' ? { requestedAt } : {}),
    ...(isThenable(channelCommit)
      ? {
          channelCommit: channelCommit as Promise<
            ChannelCommitOutcome | undefined
          >,
        }
      : {}),
  };
}

/** Marks where a result came from (see `normalizedCacheResultMetadata`). */
export function withResultMetadata(
  result: OperationResult,
  metadata: NormalizedCacheResultMetadata
): OperationResult {
  return {
    ...result,
    extensions: {
      ...result.extensions,
      [NORMALIZED_CACHE_RESULT_METADATA_KEY]: metadata,
    },
  };
}

// zone.js replaces the global Promise, so a native async function's promise
// fails `instanceof Promise` in the app.
function isThenable(value: unknown): value is PromiseLike<unknown> {
  return (
    typeof value === 'object' &&
    value !== null &&
    typeof (value as { then?: unknown }).then === 'function'
  );
}
