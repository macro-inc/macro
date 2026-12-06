import { firstOrAborted } from '@core/util/abort-signal';
import { fireAndForget } from '@core/util/fireAndForget';
import { normalizedCacheResultMetadata } from '@graphql-cache/exchange/cache-result-metadata';
import { queueAttemptOf } from '@graphql-cache/exchange/mutation-queue-runner';
import { optimisticContextOf } from '@graphql-cache/exchange/optimistic';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { Telemetry } from '@macro-inc/observability';
import {
  type Exchange,
  makeResult,
  type Operation,
  type OperationResult,
} from '@urql/core';
import { filter, makeSubject, map, merge, pipe } from 'wonka';
import {
  RecoverEmailThreadFolderRowDocument,
  type RecoverEmailThreadFolderRowQuery,
} from './graphql/generated/graphql';

/** The read waits behind the cache's queue for its own write. */
const RECHECK_TIMEOUT_MS = 15_000;

/** A restore's hold on realtime deletions: a thread's deletion that arrives
 * while `holds` says the restore holds the thread is taken off the socket,
 * and `defer` is handed the recheck to run once that restore is answered. */
export type EmailThreadDeletionDeferral = {
  holds: (threadId: string) => boolean;
  defer: (recheck: () => void) => void;
};

/** Each restore's registration order: a later restore of a thread takes
 * over a deletion an earlier one rechecked. */
const deferrals = new Map<EmailThreadDeletionDeferral, number>();
let registrations = 0;

/** A restore registers while it holds its threads: the Trash it undoes
 * publishes a deletion that can reach the cache after the restore and remove
 * the thread it brought back. */
export function deferEmailThreadDeletions(
  deferral: EmailThreadDeletionDeferral
): () => void {
  registrations += 1;
  deferrals.set(deferral, registrations);
  return () => {
    deferrals.delete(deferral);
  };
}

/** A Trash by its optimistic mutation uuid and, once queued, its queue
 * transaction: the restore that undoes it can take the same uuid. */
export type EmailTrashWrite = {
  uuid: string;
  transactionId: () => string | undefined;
};

/** A restore batch taking the re-reads of the Trashes it undoes. */
type RereadTaker = { trashes: readonly EmailTrashWrite[]; took: boolean };

const rereadTakers = new Set<RereadTaker>();

export type EmailTrashRereads = {
  stop: () => void;
  /** Whether a Trash skipped its re-read for this restore. */
  took: () => boolean;
};

/** A queued restore reads the Mail lists again once it is answered. Until
 * then the Trashes it undoes skip their own re-read after they commit: it is
 * read before the restore is sent and leaves the threads out. */
export function leaveEmailTrashRereadsToRestore(
  trashes: readonly EmailTrashWrite[]
): EmailTrashRereads {
  const taker: RereadTaker = { trashes, took: false };
  if (trashes.length > 0) rereadTakers.add(taker);
  return {
    stop: () => {
      rereadTakers.delete(taker);
    },
    took: () => taker.took,
  };
}

/** For the cache's re-reads after a write commits: true when the write is a
 * Trash whose restore reads the lists instead. */
export function emailTrashRereadLeftToRestore(
  mutation: Operation | undefined
): boolean {
  if (!mutation || rereadTakers.size === 0) return false;
  const attempt = queueAttemptOf(mutation);
  const uuid = attempt?.mutation?.uuid ?? optimisticContextOf(mutation)?.uuid;
  if (uuid === undefined) return false;
  const isTrash = (trash: EmailTrashWrite) => {
    if (trash.uuid !== uuid) return false;
    const transactionId = trash.transactionId();
    return (
      transactionId === undefined ||
      attempt === undefined ||
      attempt.transactionId === transactionId
    );
  };
  let taken = false;
  for (const taker of rereadTakers) {
    if (!taker.trashes.some(isTrash)) continue;
    taker.took = true;
    taken = true;
  }
  return taken;
}

type RecoveredThread = Extract<
  NonNullable<RecoverEmailThreadFolderRowQuery['user']['soupEntity']>,
  { __typename: 'GraphqlSoupEmailThread' }
>;

/** A Trash's own prediction takes exactly these away. */
function inMail(
  thread: Pick<
    RecoveredThread,
    'inboxVisible' | 'mailAllPreview' | 'mailDraftPreview' | 'mailSentPreview'
  >
): boolean {
  return (
    thread.inboxVisible ||
    thread.mailAllPreview != null ||
    thread.mailDraftPreview != null ||
    thread.mailSentPreview != null
  );
}

type PatchKind = 'deletion' | 'update';

/** A thread the patch takes out of Mail: the Trash's deletion, or an update
 * read from the primary before the restore committed, which has the thread
 * out of the Inbox and reaches the socket after the restore's answer. */
function threadLeavingMail(
  patch: unknown
): { threadId: string; kind: PatchKind } | undefined {
  if (typeof patch !== 'object' || patch === null) return;
  const { __typename, graphqlTypeName, entityId, item } = patch as Record<
    string,
    unknown
  >;
  if (
    __typename === 'GraphqlCacheDeletion' &&
    graphqlTypeName === 'GraphqlSoupEmailThread' &&
    typeof entityId === 'string'
  )
    return { threadId: entityId, kind: 'deletion' };
  if (__typename !== 'SoupUpdated' || typeof item !== 'object' || !item) return;
  const thread = item as Record<string, unknown>;
  return thread.__typename === 'GraphqlSoupEmailThread' &&
    thread.inboxVisible === false &&
    typeof thread.id === 'string'
    ? { threadId: thread.id, kind: 'update' }
    : undefined;
}

/** Offers a thread's deletion to the restores registered after `after`,
 * oldest first: true when one holds the thread and takes the deletion. */
function deferDeletion(
  threadId: string,
  after: number,
  recheck: (claimant: number) => void
): boolean {
  for (const [{ holds, defer }, order] of deferrals) {
    if (order <= after || !holds(threadId)) continue;
    defer(() => recheck(order));
    return true;
  }
  return false;
}

/** The result without the thread deletions a restore defers. A frame left
 * with no updates still carries its error or its end. */
export function withoutDeferredEmailDeletions(
  result: OperationResult,
  recheck: (
    threadId: string,
    deletion: unknown,
    claimant: number,
    kind: PatchKind
  ) => void
): OperationResult {
  if (result.operation.kind !== 'subscription' || deferrals.size === 0)
    return result;
  const data = result.data as { soupUpdates?: unknown } | null | undefined;
  const patches = data?.soupUpdates;
  if (!Array.isArray(patches)) return result;
  const kept = patches.filter((patch) => {
    const leaving = threadLeavingMail(patch);
    return (
      leaving === undefined ||
      !deferDeletion(leaving.threadId, 0, (claimant) =>
        recheck(leaving.threadId, patch, claimant, leaving.kind)
      )
    );
  });
  if (kept.length === patches.length) return result;
  return { ...result, data: { ...data, soupUpdates: kept } };
}

const OUTCOME = 'email.deletion_recheck.outcome';

/** Each patch passed on once its restore was answered and the primary
 * showed the thread gone or out of Mail, by the restores registered then. */
const confirmedPatches = new WeakMap<object, number>();

/** Whether a restore that began after a thread's deletion passed this
 * exchange, or after it was confirmed, holds the thread: a cache that hands
 * the deletion on late would take back the thread that restore brings back. */
export function emailDeletionPredatesRestore(
  patch: object,
  threadId: string
): boolean {
  const confirmedAt = confirmedPatches.get(patch) ?? 0;
  for (const [{ holds }, order] of deferrals)
    if (order > confirmedAt && holds(threadId)) return true;
  return false;
}

/**
 * Place after the normalized-cache exchange (toward the transport). A Trash's
 * realtime deletion, or an update that has the thread out of the Inbox, that
 * arrives while a restore holds the thread does not reach the cache. Once the
 * restore is answered the thread is read again from the primary, and the
 * patch goes on to the cache and its readers only if the thread is gone or
 * out of Mail then: trashed again elsewhere, or the restore was refused.
 */
export function createEmailRestoreDeletionExchange(): Exchange {
  return ({ client, forward }) => {
    const confirmed = makeSubject<OperationResult>();
    const recheck = (
      frame: OperationResult,
      threadId: string,
      deletion: unknown,
      claimant: number,
      kind: PatchKind
    ) => {
      // A socket stamps each frame; the operation keeps the session it was
      // sent under.
      const generation: unknown =
        frame.extensions?.cacheSessionGeneration ??
        frame.operation.context.cacheSessionGeneration;
      const isCurrent = () =>
        typeof generation !== 'string' ||
        cacheSessionGeneration.isCurrent(generation);
      fireAndForget(
        Telemetry.span('email.trash.deletion_recheck', async (span) => {
          span.setAttr('email.thread_id', threadId);
          span.setAttr('email.deletion_recheck.patch', kind);
          if (!isCurrent()) {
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
          if (!isCurrent()) {
            span.setAttr(OUTCOME, 'unread');
            return;
          }
          // The primary's answer decides: in a busy cache, the Trash's own late
          // writes can land between this answer and a read of it.
          const thread = read.data?.user?.soupEntity;
          if (
            thread?.__typename === 'GraphqlSoupEmailThread' &&
            inMail(thread)
          ) {
            span.setAttr(OUTCOME, 'kept');
            return;
          }
          // Its own write lands first, so the deletion has the last word.
          const metadata = normalizedCacheResultMetadata(read);
          if (metadata?.source === 'live-network') await metadata.persistence;
          // A restore of the thread begun after this one was answered may
          // already predict it back: it rechecks once it is answered.
          if (
            deferDeletion(threadId, claimant, (next) =>
              recheck(frame, threadId, deletion, next, kind)
            )
          ) {
            span.setAttr(OUTCOME, 'deferred');
            return;
          }
          span.setAttr(OUTCOME, 'deleted');
          if (typeof deletion === 'object' && deletion !== null)
            confirmedPatches.set(deletion, registrations);
          if (isCurrent())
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
            withoutDeferredEmailDeletions(
              result,
              (threadId, deletion, claimant, kind) =>
                recheck(result, threadId, deletion, claimant, kind)
            )
          )
        ),
        confirmed.source,
      ]);
  };
}
