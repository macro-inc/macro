import {
  draftFormAttachments,
  forwardedAttachmentIntentKey,
} from '@app/features/email-compose/core/draft-form-attachments';
import type {
  DraftAttempt,
  LocalDraft,
} from '@app/features/email-compose/core/local-draft';
import { crmSnapshotAuthorization } from '@app/lib/urql-solid/authorization';
import { toast } from '@core/component/Toast/Toast';
import { fireAndForget } from '@core/util/fireAndForget';
import { ThrownResultError } from '@core/util/result';
import { StaleCacheAuthorityError } from '@graphql-cache/authority';
import {
  readRecordsByKeys,
  selectRecords,
} from '@graphql-cache/exchange/record-selection';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { Telemetry } from '@macro-inc/observability';
import {
  EmailDraftThreadFieldsFragmentDoc,
  EmailThreadMessageFieldsFragmentDoc,
} from '@service-storage/graphql/generated/graphql';
import {
  assertEmailDraftQueueAvailable,
  getGraphqlCacheHost,
  getGraphqlSoupClient,
  graphqlCacheEnabled,
  graphqlCacheRecoveryState,
  graphqlDraftQueueBlocked,
  retryGraphqlCacheInitialization,
} from '@service-storage/graphql-soup';
import { ResultAsync } from 'neverthrow';
import { queryClient } from '../client';
import { invalidateAllSoup } from '../soup/cache';
import {
  draftFailureCode,
  executeGraphqlDeleteEmailDraft,
  executeGraphqlSaveEmailDraft,
  type GraphqlSaveEmailDraftArgs,
  type SaveEmailDraftFailureCode,
} from './graphql/draft';
import { mapGraphqlEmailMessage } from './graphql/mapper';
import { emailKeys } from './keys';
import {
  abandonDraftDelete,
  beginDraftAttempt,
  clearRemovedForwardedReceipts,
  draftSyncPaused,
  emailSendOwnsDraft,
  localDraftMessage,
  localDraftStore,
  markDraftAttemptQueued,
  readLocalDraft,
  readLocalEmailSends,
  restoreLocalAttachments,
  resumeLocalDraft,
  watchLocalEmailSends,
} from './local-drafts';
import { emailSendDelivering, isEmailSendIntent } from './send-intent';
import { fetchAndCacheThread, fetchFreshEmailThread } from './thread';

export {
  assertEmailDraftQueueAvailable,
  graphqlCacheRecoveryState,
  retryGraphqlCacheInitialization as recoverDraftSynchronization,
};

export async function retryEmailDraftSynchronization(
  id: string
): Promise<void> {
  await retryGraphqlCacheInitialization();
  await resumeLocalDraft(id);
}

/** Read content and persistence state together, including resolved local handles. */
export async function readEmailDraft(
  draftId: string,
  options: { attachments?: boolean } = {}
) {
  const local = await readLocalDraft(draftId);
  const host = getGraphqlCacheHost();
  const cached = host
    ? await ResultAsync.fromPromise(
        readRecordsByKeys(
          host,
          selectRecords(EmailThreadMessageFieldsFragmentDoc),
          [`GraphqlSoupEmailMessage:${local?.serverDraftId ?? draftId}`]
        ),
        (error: unknown) => error
      )
    : undefined;
  // The independent working copy remains readable when cache startup fails.
  // Without one, preserve the read error rather than inventing an empty draft.
  if (cached?.isErr() && !local) throw cached.error;
  const selected = cached?.isOk() ? cached.value.records[0] : undefined;
  const serverDraft = selected?.record.isDraft
    ? mapGraphqlEmailMessage(selected.record)
    : undefined;
  const sameGeneration =
    !!local?.serverDraftId &&
    local.serverDraftId === serverDraft?.db_id &&
    (local.content.draft_generation ?? 0) ===
      (serverDraft.draft_generation ?? 0);
  const registeredForwarded =
    sameGeneration &&
    options.attachments !== false &&
    !selected?.identity?.pending &&
    (local.removedForwardedAttachments?.length ||
      local.attachments.some((file) => file.type === 'forwarded'))
      ? new Set(serverDraft.attachments_forwarded.map((a) => a.attachment_id))
      : undefined;
  // Cancellation advances the server generation before restoring the local copy.
  // An older accepted/sent cache record must not hide that restored draft.
  // At the same or newer generation, server delivery state remains authoritative.
  if (
    selected &&
    (!local ||
      ((selected.record.draftGeneration ?? 0) >=
        (local.content.draft_generation ?? 0) &&
        (!selected.record.isDraft || local.status === 'synced')))
  ) {
    // The save can settle before the forwarded attachment POSTs. Restore the
    // working copy's intended files when the cached draft lacks them.
    let draft = serverDraft;
    let workingCopy = local;
    let attachments;
    if (local && serverDraft && registeredForwarded) {
      const forwarded = local.attachments.filter(
        (file) => file.type === 'forwarded'
      );
      const missing = forwarded.filter(
        (file) => !registeredForwarded.has(file.attachmentId)
      );
      const hasReceipt = missing.some(
        (file) => file.registrationPending === false
      );
      const removedFiles = new Set(
        local.removedForwardedAttachments?.map((file) => file.attachmentId)
      );
      const hasCachedRemoval = [...removedFiles].some((id) =>
        registeredForwarded.has(id)
      );
      // The cache may predate a receipt or show a removal by another device.
      let fresh: typeof serverDraft | undefined;
      if (hasReceipt || hasCachedRemoval) {
        const thread = await fetchFreshEmailThread(
          serverDraft.thread_db_id,
          serverDraft.db_id
        ).catch((error) => {
          if (
            error instanceof ThrownResultError &&
            error.errors.some(({ code }) =>
              ['UNAUTHORIZED', 'FORBIDDEN', 'NOT_FOUND'].includes(code)
            )
          )
            throw error;
          return undefined;
        });
        fresh = thread?.messages.find(
          (message) => message.db_id === serverDraft.db_id
        );
        if (thread && !fresh)
          throw new ThrownResultError([
            {
              code: 'NOT_FOUND',
              message: 'Email draft is no longer available',
            },
          ]);
        if (fresh && !fresh.is_draft)
          throw new ThrownResultError([
            {
              code: 'NOT_FOUND',
              message: 'Email message is no longer a draft',
            },
          ]);
        if (fresh) {
          draft = fresh;
          if (fresh.draft_generation !== serverDraft.draft_generation)
            workingCopy = undefined;
        }
      }
      if (missing.length || hasCachedRemoval) {
        const cancelled = new Set(
          workingCopy?.removedForwardedAttachments?.map(
            forwardedAttachmentIntentKey
          )
        );
        const saved = draftFormAttachments(draft).map((file) =>
          !fresh &&
          file.type === 'forwarded' &&
          removedFiles.has(file.attachmentId)
            ? { ...file, registrationUnverified: true }
            : file
        );
        const savedIds = new Set(saved.map((file) => file.attachmentId));
        const recoverable = [];
        const removed = new Set<string>();
        if (workingCopy) {
          for (const file of forwarded) {
            if (savedIds.has(file.attachmentId)) continue;
            const removing = cancelled.has(forwardedAttachmentIntentKey(file));
            if (file.registrationPending === true && !removing)
              recoverable.push(file);
            if (file.registrationPending === false || removing) {
              if (fresh) removed.add(file.attachmentId);
              else
                recoverable.push({
                  ...file,
                  registrationPending: false,
                  registrationUnverified: true,
                });
            }
          }
          if (removed.size)
            await clearRemovedForwardedReceipts(local, removed).catch(
              reportError
            );
        }
        attachments = [...saved, ...recoverable];
      }
    }
    return {
      draft,
      persistence: selected.identity?.pending
        ? ('queued' as const)
        : ('committed' as const),
      mutationUuid: local?.key ?? selected.identity?.mutationUuid ?? undefined,
      local: draft ? workingCopy : undefined,
      ...(attachments ? { attachments } : {}),
    };
  }
  const discarding = local?.status === 'deleting';
  if (local && (!discarding || options.attachments === false)) {
    return {
      draft: localDraftMessage(local),
      // Upload receipts are separate from the body save. Pending files must
      // not demote an acknowledged server identity to a client handle.
      persistence:
        local.serverDraftId && local.acknowledgedRevision >= local.revision
          ? ('committed' as const)
          : ('queued' as const),
      mutationUuid: local.key,
      local,
      attachments:
        options.attachments === false
          ? undefined
          : registeredForwarded
            ? await restoreLocalAttachments(local, registeredForwarded)
            : await restoreLocalAttachments(local),
    };
  }
  if (!selected) return;
  return {
    draft: serverDraft,
    persistence: selected.identity?.pending
      ? ('queued' as const)
      : ('committed' as const),
    mutationUuid: selected.identity?.mutationUuid ?? undefined,
  };
}

/** Subscribers read durable state; missing a notification is harmless on remount. */
export function watchEmailDrafts(
  changed: (settlement?: {
    mutationUuid?: string;
    failed: boolean;
    code?: DraftWriteRejection;
  }) => void
): () => void {
  // A surface can enable the queue after mounting, before its first write
  // initializes the client. Subscribe to that host before any save settles.
  getGraphqlSoupClient();
  const host = getGraphqlCacheHost();
  const cache = host?.onCacheChanged(() => changed());
  const local = localDraftStore.subscribe(() => changed());
  const settlement = host?.onMutationSettled((result) => {
    if (
      result.status === 'permanently-failed' &&
      result.errorCode === 'LOCAL_SUPERSEDED'
    ) {
      changed();
      return;
    }
    const code =
      result.status === 'permanently-failed'
        ? draftFailureCode(result.errorCode)
        : undefined;
    changed({
      mutationUuid: result.mutationUuid,
      failed: result.status === 'permanently-failed',
      code,
    });
  });
  return () => {
    local();
    cache?.();
    settlement?.();
  };
}

/**
 * Whether a surface's draft writes ride the durable GraphQL mutation queue,
 * where offline writes persist locally and replay as idempotent upserts
 * keyed by client handles. The uncached fallback client has no queue, so REST
 * remains the fallback there.
 */
export function draftQueueActive(): boolean {
  return graphqlCacheEnabled() || graphqlDraftQueueBlocked();
}

/** A server rejection of a draft write; autosave never retries these. */
export type DraftWriteRejection = Exclude<SaveEmailDraftFailureCode, 'NETWORK'>;

export type QueuedDraftSave =
  | { kind: 'committed'; draftId: string; threadId: string }
  /** Durably accepted under the caller's handles; the server may not know them yet. */
  | { kind: 'queued' }
  | { kind: 'rejected'; code: DraftWriteRejection };

export type QueuedDraftDelete =
  | { kind: 'committed' | 'queued' }
  | { kind: 'rejected'; code: DraftWriteRejection };

const reportError = (error: unknown) =>
  Telemetry.error(error instanceof Error ? error : new Error(String(error)));

/**
 * Notices and cache repair for a failed write, matching the REST mutations'
 * onError. A transport failure throws — the write was never enqueued and the
 * next save may retry it. A draft sent from another device gets its thread
 * refreshed; the caller drops the local draft.
 */
function rejection(
  code: SaveEmailDraftFailureCode,
  message: string,
  threadId: string
): DraftWriteRejection {
  if (code === 'NETWORK') {
    toast.failure(message);
    throw new Error(`${message}: network`);
  }
  if (code === 'DRAFT_ALREADY_SENT') {
    fireAndForget(fetchAndCacheThread(threadId), 'email-draft-queue');
  } else {
    toast.failure(message);
    reportError(new Error(`${message}: ${code}`));
  }
  return code;
}

const SNAPSHOT_READ_ATTEMPTS = 3;

/** The draft and thread records a queued write rebases onto, when cached. */
export async function readCachedDraftAndThread(
  draftId: string,
  threadId: string
): Promise<
  Pick<
    GraphqlSaveEmailDraftArgs,
    | 'draftId'
    | 'threadDbId'
    | 'existingDraft'
    | 'existingThread'
    | 'authorizationEpoch'
    | 'mutationUuid'
  >
> {
  const authorizationEpoch = crmSnapshotAuthorization().epoch;
  const empty = {
    draftId,
    threadDbId: threadId,
    existingDraft: undefined,
    existingThread: undefined,
    mutationUuid: undefined,
    authorizationEpoch,
  };
  const host = getGraphqlCacheHost();
  if (!host || crmSnapshotAuthorization().paused) return empty;
  // Settlement can land between these reads. Compose from one revision so a
  // local draft is never combined with a thread already using its server ID.
  for (let attempt = 0; attempt < SNAPSHOT_READ_ATTEMPTS; attempt++) {
    const records = await Promise.all([
      readRecordsByKeys(
        host,
        selectRecords(EmailThreadMessageFieldsFragmentDoc),
        [`GraphqlSoupEmailMessage:${draftId}`]
      ),
      readRecordsByKeys(
        host,
        selectRecords(EmailDraftThreadFieldsFragmentDoc),
        [`GraphqlSoupEmailThread:${threadId}`]
      ),
    ]).catch((error: unknown) => {
      if (
        error instanceof StaleCacheAuthorityError ||
        crmSnapshotAuthorization().paused ||
        !cacheSessionGeneration.isCurrent(authorizationEpoch)
      )
        return undefined;
      throw error;
    });
    if (
      !records ||
      crmSnapshotAuthorization().paused ||
      !cacheSessionGeneration.isCurrent(authorizationEpoch)
    )
      return empty;
    const [draft, thread] = records;
    if (draft.revision !== thread.revision) continue;
    const mutationUuid = draft.records[0]?.identity?.mutationUuid;
    return {
      draftId: draft.records[0]?.record.id ?? draftId,
      threadDbId: thread.records[0]?.record.id ?? threadId,
      existingDraft: draft.records[0]?.record,
      existingThread: thread.records[0]?.record,
      mutationUuid: mutationUuid ?? undefined,
      authorizationEpoch,
    };
  }
  throw new Error('Email draft cache kept changing; retry the draft write');
}

type QueuedSaveInput = {
  args: GraphqlSaveEmailDraftArgs;
  waitForCommit?: boolean;
};

/**
 * The latest save of each reply whose target this device is still delivering.
 * The server holds that target as a draft until the provider confirms it and
 * refuses a reply to a draft, so the save waits here, off the mutation queue,
 * and goes out when the delivery settles.
 */
const heldSaves = new Map<string, QueuedSaveInput>();
let stopWatchingSends: (() => void) | undefined;
let releasing: Promise<void> = Promise.resolve();

async function replyTargetDelivering(replyingToId: unknown): Promise<boolean> {
  if (replyingToId == null) return false;
  const sends = (await readLocalEmailSends()).filter(isEmailSendIntent);
  return emailSendDelivering(sends, String(replyingToId));
}

function holdSave(input: QueuedSaveInput) {
  heldSaves.set(String(input.args.draftId), input);
  stopWatchingSends ??= watchLocalEmailSends(() => {
    const previous = releasing;
    releasing = (async () => {
      await previous;
      await releaseHeldSaves();
    })();
    fireAndForget(releasing, 'email-draft-queue');
  });
}

async function releaseHeldSaves() {
  for (const [draftId, input] of [...heldSaves]) {
    try {
      if (await replyTargetDelivering(input.args.replyingToId)) continue;
      // A newer save of this draft took the slot while the read was pending.
      if (heldSaves.get(draftId) !== input) continue;
      heldSaves.delete(draftId);

      // Sent or discarded since: nothing is left to save.
      const local = await readLocalDraft(draftId);
      if (!local || local.status === 'deleting') continue;
      if (await emailSendOwnsDraft(local.draftId)) continue;

      await saveEmailDraftQueued(input);
    } catch (error) {
      reportError(error);
    }
  }
  if (heldSaves.size) return;
  stopWatchingSends?.();
  stopWatchingSends = undefined;
}

/** Saves over the queue; a commit mirrors useSaveDraftMutation's cache effects. */
export async function saveEmailDraftQueued(
  input: QueuedSaveInput
): Promise<QueuedDraftSave> {
  getGraphqlSoupClient();
  assertEmailDraftQueueAvailable();
  const local = await readLocalDraft(String(input.args.draftId));
  if (local && draftSyncPaused(local))
    return { kind: 'rejected', code: draftFailureCode(local.errorCode) };
  if (await replyTargetDelivering(input.args.replyingToId)) {
    holdSave({ args: input.args });
    return { kind: 'queued' };
  }
  heldSaves.delete(String(input.args.draftId));
  const attempt = local
    ? await beginDraftAttempt(
        { ...local, revision: input.args.localRevision ?? local.revision },
        'save'
      )
    : undefined;
  // The draft is being discarded. A save that still arrives, such as a closed
  // composer's last flush, must not take the discard's place in the queue.
  if (local && !attempt) {
    Telemetry.info('email_draft.save_yielded_to_discard', {
      'email_draft.draft_id': local.key,
    });
    return { kind: 'queued' };
  }
  const cached = await readCachedDraftAndThread(
    String(input.args.draftId),
    input.args.threadDbId
  );
  const client = getGraphqlSoupClient();
  assertEmailDraftQueueAvailable();
  const outcome = await executeGraphqlSaveEmailDraft(
    client,
    {
      ...input.args,
      ...cached,
      ...(local ? { draftId: local.draftId, clientMetadata: attempt } : {}),
      mutationUuid:
        input.args.mutationUuid ??
        cached.mutationUuid ??
        local?.key ??
        String(input.args.draftId),
    },
    input.waitForCommit
  );
  if (outcome.kind === 'failed') {
    // The draft's own send was admitted while this save was on the wire. The
    // send carries the content, so the refusal is not a failure to report.
    const draftId = local?.draftId ?? String(input.args.draftId);
    if (await emailSendOwnsDraft(draftId, attempt)) return { kind: 'queued' };

    return {
      kind: 'rejected',
      code: rejection(
        outcome.code,
        'Failed to save draft',
        input.args.threadDbId
      ),
    };
  }
  if (
    outcome.kind === 'queued' ||
    outcome.kind === 'committed-without-content'
  ) {
    if (attempt) {
      try {
        await markDraftAttemptQueued(attempt);
      } catch (error) {
        reportError(error);
      }
    }
    return { kind: 'queued' };
  }
  refreshAfterCommittedSave();
  return {
    kind: 'committed',
    draftId: outcome.draftId,
    threadId: outcome.threadId,
  };
}

/** A committed save's cache effects; a failure here never fails the save. */
function refreshAfterCommittedSave() {
  queryClient.invalidateQueries({ queryKey: emailKeys.previews._def });
}

/**
 * Records a discard beside the working copy before the composer waits for
 * its saves: a save not yet queued yields to it, the delete reuses it, and
 * the next tab finishes it if this one closes first.
 */
export async function requestEmailDraftDiscard(draftId: string): Promise<void> {
  // A blocked queue refuses the delete, which would leave the request behind.
  if (graphqlDraftQueueBlocked()) return;
  const local = await readLocalDraft(draftId);
  if (local) await beginDraftAttempt(local, 'delete');
}

type DraftDeleteInput = {
  draftGeneration?: number;
  draftId: string;
  threadId: string;
  completingThread?: boolean;
};

/** Deletes over the queue; a commit mirrors useDeleteDraftMutation's cache effects. */
export async function deleteEmailDraftQueued(
  input: DraftDeleteInput
): Promise<QueuedDraftDelete> {
  getGraphqlSoupClient();
  assertEmailDraftQueueAvailable();
  heldSaves.delete(input.draftId);
  const local = await readLocalDraft(input.draftId);
  const attempt = local ? await beginDraftAttempt(local, 'delete') : undefined;
  return await queueDraftDelete(input, local, attempt);
}

/** `resuming` replays a closed tab's discard: failing to queue it says nothing. */
async function queueDraftDelete(
  input: DraftDeleteInput,
  local: LocalDraft | undefined,
  attempt: DraftAttempt | undefined,
  resuming = false
): Promise<QueuedDraftDelete> {
  const abandon = async () => {
    if (attempt) await abandonDraftDelete(attempt).catch(reportError);
  };
  // A delete that never reaches the queue, as when a stalled cache does not
  // answer, leaves the request for the next start to queue.
  const cached = await readCachedDraftAndThread(input.draftId, input.threadId);
  const client = getGraphqlSoupClient();
  assertEmailDraftQueueAvailable();
  const outcome = await executeGraphqlDeleteEmailDraft(client, {
    existingDraft: cached.existingDraft,
    existingThread: cached.existingThread,
    authorizationEpoch: cached.authorizationEpoch,
    mutationUuid: cached.mutationUuid ?? local?.key ?? input.draftId,
    draftId: local?.draftId ?? String(cached.draftId),
    clientMetadata: attempt,
    draftGeneration:
      input.draftGeneration ??
      local?.content.draft_generation ??
      cached.existingDraft?.draftGeneration ??
      0,
    threadDbId: cached.threadDbId,
  });
  if (outcome.kind === 'failed') {
    // Only the server's refusal ends the request. One the cache did not take
    // this time stays, and the next start tries again.
    if (outcome.code === 'NETWORK' && resuming)
      throw new Error('Interrupted draft discard was not queued');
    if (outcome.code !== 'NETWORK') await abandon();
    return {
      kind: 'rejected',
      code: rejection(outcome.code, 'Failed to delete draft', input.threadId),
    };
  }
  if (outcome.kind === 'queued') {
    if (attempt) {
      try {
        await markDraftAttemptQueued(attempt);
      } catch (error) {
        reportError(error);
      }
    }
    return { kind: 'queued' };
  }
  try {
    queryClient.invalidateQueries({ queryKey: emailKeys.previews._def });
    if (!input.completingThread) {
      invalidateAllSoup();
    }
  } catch (error) {
    reportError(error);
  }
  return { kind: 'committed' };
}

/**
 * Queues the delete of a working copy whose discard a closed tab requested
 * but never queued, under the attempt that tab recorded.
 */
export async function finishInterruptedDraftDiscard(
  draft: LocalDraft
): Promise<void> {
  const threadId = draft.serverThreadId ?? draft.threadId;
  const requested = draft.deleteAttemptId;
  if (!threadId || !requested) return;
  await Telemetry.span('email.draft_discard.resume', async (span) => {
    span.setAttr('email.draft_id', draft.draftId);
    getGraphqlSoupClient();
    assertEmailDraftQueueAvailable();
    const current = await readLocalDraft(draft.draftId);
    const attempt =
      current && (await beginDraftAttempt(current, 'delete', requested));
    if (!current || !attempt) {
      span.setAttr('email.draft_discard.outcome', 'superseded');
      return;
    }
    const outcome = await queueDraftDelete(
      {
        draftId: draft.draftId,
        threadId,
        draftGeneration: current.content.draft_generation,
      },
      current,
      attempt,
      true
    );
    span.setAttr('email.draft_discard.outcome', outcome.kind);
  });
}
