import { firstOrAborted } from '@core/util/abort-signal';
import { fireAndForget } from '@core/util/fireAndForget';
import { normalizedCacheResultMetadata } from '@graphql-cache/exchange/cache-result-metadata';
import {
  readRecordsByKeys,
  selectRecords,
} from '@graphql-cache/exchange/record-selection';
import type { CacheHost } from '@graphql-cache/host/types';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { Telemetry } from '@macro-inc/observability';
import { type Exchange, makeResult, type OperationResult } from '@urql/core';
import { filter, makeSubject, map, merge, pipe } from 'wonka';
import {
  type EmailTrashRestoreFieldsFragment,
  EmailTrashRestoreFieldsFragmentDoc,
  RecoverEmailThreadFolderRowDocument,
} from './graphql/generated/graphql';

/** The read waits behind the cache's queue for its own write. */
const RECHECK_TIMEOUT_MS = 15_000;

/** Takes a realtime deletion of a thread off the socket when a restore holds
 * the thread: true when it does, and then `recheck` runs once that restore
 * is answered. */
export type EmailThreadDeletionDeferral = (
  threadId: string,
  recheck: () => void
) => boolean;

const deferrals = new Set<EmailThreadDeletionDeferral>();

/** A restore registers while it holds its threads: the Trash it undoes
 * publishes a deletion that can reach the cache after the restore and remove
 * the thread it brought back. */
export function deferEmailThreadDeletions(
  deferral: EmailThreadDeletionDeferral
): () => void {
  deferrals.add(deferral);
  return () => {
    deferrals.delete(deferral);
  };
}

const MAIL_MEMBERSHIP = selectRecords(EmailTrashRestoreFieldsFragmentDoc);

/** A Trash's own prediction takes exactly these away. */
function inMail(thread: EmailTrashRestoreFieldsFragment): boolean {
  return (
    thread.inboxVisible ||
    thread.mailAllPreview != null ||
    thread.mailDraftPreview != null ||
    thread.mailSentPreview != null
  );
}

function deletedThreadId(patch: unknown): string | undefined {
  if (typeof patch !== 'object' || patch === null) return;
  const { __typename, graphqlTypeName, entityId } = patch as Record<
    string,
    unknown
  >;
  return __typename === 'GraphqlCacheDeletion' &&
    graphqlTypeName === 'GraphqlSoupEmailThread' &&
    typeof entityId === 'string'
    ? entityId
    : undefined;
}

/** The result without the thread deletions a restore defers. A frame left
 * with no updates still carries its error or its end. */
export function withoutDeferredEmailDeletions(
  result: OperationResult,
  recheck: (threadId: string, deletion: unknown) => void
): OperationResult {
  if (result.operation.kind !== 'subscription' || deferrals.size === 0)
    return result;
  const data = result.data as { soupUpdates?: unknown } | null | undefined;
  const patches = data?.soupUpdates;
  if (!Array.isArray(patches)) return result;
  const kept = patches.filter((patch) => {
    const threadId = deletedThreadId(patch);
    return (
      threadId === undefined ||
      ![...deferrals].some((defer) =>
        defer(threadId, () => recheck(threadId, patch))
      )
    );
  });
  if (kept.length === patches.length) return result;
  return { ...result, data: { ...data, soupUpdates: kept } };
}

const OUTCOME = 'email.deletion_recheck.outcome';

/**
 * Place after the normalized-cache exchange (toward the transport). A Trash's
 * realtime deletion that arrives while a restore holds the thread does not
 * reach the cache. Once the restore is answered the thread is read again from
 * the primary, and the deletion goes on to the cache and its readers only if
 * the thread is gone or out of Mail then: trashed again elsewhere, or the
 * restore was refused.
 */
export function createEmailRestoreDeletionExchange(
  host: Pick<CacheHost, 'readRecordsByKeys'> | undefined
): Exchange {
  return ({ client, forward }) => {
    const confirmed = makeSubject<OperationResult>();
    const recheck = (
      frame: OperationResult,
      threadId: string,
      deletion: unknown
    ) => {
      // A socket stamps each frame; the operation keeps the session it was
      // sent under.
      const generation: unknown =
        frame.extensions?.cacheSessionGeneration ??
        frame.operation.context.cacheSessionGeneration;
      const isCurrent = () =>
        typeof generation !== 'string' ||
        cacheSessionGeneration.isCurrent(generation);
      const key = `GraphqlSoupEmailThread:${threadId}`;
      fireAndForget(
        Telemetry.span('email.trash.deletion_recheck', async (span) => {
          span.setAttr('email.thread_id', threadId);
          if (!host || !isCurrent()) {
            span.setAttr(OUTCOME, 'unread');
            return;
          }
          const response = await firstOrAborted(
            pipe(
              client.query(
                RecoverEmailThreadFolderRowDocument,
                { threadId },
                { requestPolicy: 'network-only' }
              ),
              filter((value) => !value.stale && !value.hasNext)
            ),
            AbortSignal.timeout(RECHECK_TIMEOUT_MS)
          );
          const read = response.kind === 'value' ? response.value : undefined;
          if (!read || read.error) {
            span.setAttr(OUTCOME, 'unread');
            span.error(
              read?.error ?? new Error('Email deletion recheck timed out')
            );
            return;
          }
          // The cache derives Mail membership from the answer it writes.
          const metadata = normalizedCacheResultMetadata(read);
          if (metadata?.source === 'live-network') await metadata.persistence;
          if (!isCurrent()) {
            span.setAttr(OUTCOME, 'unread');
            return;
          }
          const cached =
            read.data?.user?.soupEntity == null
              ? undefined
              : (
                  await readRecordsByKeys(host, MAIL_MEMBERSHIP, [key])
                ).records.at(0)?.record;
          const deleted = !cached || !inMail(cached);
          span.setAttr(OUTCOME, deleted ? 'deleted' : 'kept');
          if (deleted && isCurrent())
            confirmed.next(
              makeResult(frame.operation, {
                data: { soupUpdates: [deletion] },
                extensions: frame.extensions,
              })
            );
        }),
        'email.trash.deletion_recheck'
      );
    };
    return (operations$) =>
      merge([
        pipe(
          forward(operations$),
          map((result) =>
            withoutDeferredEmailDeletions(result, (threadId, deletion) =>
              recheck(result, threadId, deletion)
            )
          )
        ),
        confirmed.source,
      ]);
  };
}
