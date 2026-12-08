import { crmSnapshotAuthorization } from '@app/lib/urql-solid/authorization';
import { TRACE_PARENT_CONTEXT_KEY } from '@app/lib/urql-solid/trace-parent-exchange';
import { fireAndForget } from '@core/util/fireAndForget';
import { withinBudget } from '@core/util/within-budget';
import {
  type OptimisticMutationEnqueued,
  optimisticMutationContext,
  optimisticMutationDispositionOf,
} from '@graphql-cache/exchange/optimistic';
import {
  readRecordsByKeys,
  selectRecords,
} from '@graphql-cache/exchange/record-selection';
import type { CacheHost } from '@graphql-cache/host/types';
import type { EmailTrashRestoreSnapshot } from '@graphql-cache/protocol';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { Telemetry, type TraceContext } from '@macro-inc/observability';
import { onEmailTrashAcknowledged } from '@service-storage/email-mailbox-effects-exchange';
import { leaveEmailTrashRereadsToRestore } from '@service-storage/email-restore-deletions';
import {
  type EmailTrashRestoreFieldsFragment,
  EmailTrashRestoreFieldsFragmentDoc,
  GroupSoupDocument,
  MailFolderSoupDocument,
  SetEmailThreadFolderStatesDocument,
  type SetEmailThreadFolderStatesInput,
  SoupDocument,
  SoupPreviewPageDocument,
  type SoupQuery,
} from '@service-storage/graphql/generated/graphql';
import {
  getGraphqlCacheHost,
  getGraphqlSoupClient,
} from '@service-storage/graphql-soup';
import { createComputed, createRoot } from 'solid-js';
import { queryAccountSession } from '../auth/account-scope';
import { shownGraphqlSoupRecord } from '../soup/graphql/active-queries';
import {
  getEmailListRevalidations,
  refreshEmailLists,
} from './list-revalidations';
import {
  EMAIL_TRASH_HOLD_MS,
  type EmailFolderWrite,
  emailFolderWrite,
  emailTrashesOf,
  emailTrashHoldsOf,
  holdEmailRestore,
  holdEmailTrash,
} from './trash-visibility';

const FOLDER_BATCH_SIZE = 32;
/** How long a Trash waits for its restore point before it is sent without. */
const RESTORE_POINT_BUDGET_MS = 250;

const TRASH_RESTORE_SELECTION = selectRecords(
  EmailTrashRestoreFieldsFragmentDoc
);

type MailListThread = Extract<
  SoupQuery['user']['soup']['items'][number],
  { __typename: 'GraphqlSoupEmailThread' }
>;

/** What a Trash keeps of a thread besides its identity. Every Mail list row
 * selects each of them, so a Trash takes them from the row a list shows from
 * the cache. */
const RESTORE_FIELDS = [
  'cacheProjection',
  'inboxVisible',
  'isSignal',
  'latestInboundMessageTs',
  'latestNonSpamMessageTs',
  'latestOutboundMessageTs',
  'mailAllPreview',
  'mailDraftPreview',
  'mailSentPreview',
] as const satisfies readonly (keyof MailListThread &
  keyof EmailTrashRestoreFieldsFragment)[];

const mailListDocuments = new Set([
  SoupDocument,
  SoupPreviewPageDocument,
  GroupSoupDocument,
  MailFolderSoupDocument,
]);

/** Each thread's Mail membership before a Trash, by thread id, with the
 * authority it was read under: a Trash fills it, and a restore given it
 * predicts the threads back as they were. */
export type EmailTrashRestorePoint = {
  threads: Map<string, EmailTrashRestoreFieldsFragment>;
  /** The threads a Mail list showed from the cache's evaluation when the
   * Trash began: until the Trash is queued, the cache's lists still have
   * them. */
  listed: Set<string>;
  authorizationEpoch?: string;
  /** The Trash's batches, each with the write that sent it. */
  trashes: { write: EmailFolderWrite; threadIds: readonly string[] }[];
};

/** What a restore predicts each thread back to, by thread id. */
type RestorePredictions = ReadonlyMap<string, EmailTrashRestoreFieldsFragment>;

const NO_PREDICTIONS: RestorePredictions = new Map();

export function emailTrashRestorePoint(): EmailTrashRestorePoint {
  return { threads: new Map(), listed: new Set(), trashes: [] };
}

/** The threads a restore brings back to the inbox, as their Trash found them. */
function restoredToInbox(
  restorePoint: EmailTrashRestorePoint | undefined,
  threadIds: readonly (string | number)[]
): (string | number)[] {
  return threadIds.filter(
    (id) => restorePoint?.threads.get(String(id))?.inboxVisible === true
  );
}

/** At Undo, before its restore can be queued: a thread a list showed from
 * the cache, whose Trash the cache has not queued yet, is still in the
 * cache's lists, so it shows again now, and a restore hold keeps it shown
 * through the Trash's prediction until the restore's own is in. Any other
 * thread stays hidden, as one of a queued Trash does: a list can show it
 * only from a server page, which the cache's evaluation overrules once the
 * Trash's prediction is queued, so it would show and drop out again. So
 * does one the restore cannot predict back (`predictableThreads`): the
 * Trash's prediction takes it out of the cache's lists once queued, and
 * the restore cannot predict any before the cache owner's generation is
 * confirmed, which can change the stamp the Trash is queued with.
 * Returns the hold's release, for once the restore holds the threads
 * itself. */
export function showEmailUndo(
  restorePoint: EmailTrashRestorePoint,
  threadIds: readonly string[]
): () => void {
  const { release } = holdEmailRestore(
    emailFolderWrite(),
    threadIds,
    restoredToInbox(restorePoint, threadIds)
  );
  const predictions = predictableThreads(restorePoint);
  const unqueued = restorePoint.trashes
    .filter(({ write }) => write.transactionId() === undefined)
    .flatMap((trash) => trash.threadIds)
    .filter((id) => restorePoint.listed.has(id) && predictions.has(id));
  emailTrashHoldsOf(unqueued)(unqueued);
  return release;
}

/** Whether a folder write made now goes through the cache's ordered queue;
 * otherwise it goes straight to the network, ahead of writes still queued. */
export function emailFolderWritesQueued(): boolean {
  return getGraphqlCacheHost() !== undefined;
}

type FolderStateOptions = {
  /** Every batch is in the cache's queue: a later write runs after them. */
  onDispatched?: () => void;
  restorePoint?: EmailTrashRestorePoint;
  /** A restore the queue admitted was refused later, wholly or in part. */
  onRestoreRefused?: () => void;
  /** Lets a list wait for replay before moving its cursor to an optimistic row. */
  onQueuedRestore?: (settled: Promise<boolean>) => void;
  /** An Undo: each batch Trash queued takes its restore under the Trash's
   * own uuid, so the queue drops the Trash if it has not sent it yet. */
  replaceTrash?: boolean;
};

type BatchOptions = FolderStateOptions & {
  /** Threads whose Trash hold this batch's restore releases once answered. */
  heldUntilAnswered: readonly string[];
  releaseHeld: (threadIds: readonly string[]) => void;
  /** This batch's restore prediction is in the cache's queue. */
  onPredictionQueued?: () => void;
  /** The Trashes hiding the threads when the restore began. */
  undoneTrashes: readonly EmailFolderWrite[];
  /** The Trash batch this restore replaces, whose uuid it takes. */
  replaces?: EmailFolderWrite;
  /** What a restore predicts each thread back to, by thread id. */
  predictions: RestorePredictions;
};

/** The batches a write sends: an Undo's restore keeps each batch the cache
 * queued for its Trash, to send under that Trash's uuid. */
function folderBatches(
  threadIds: readonly string[],
  undo: EmailTrashRestorePoint | undefined
): { threadIds: readonly string[]; replaces?: EmailFolderWrite }[] {
  const wanted = new Set(threadIds.map(String));
  const replaced = (undo?.trashes ?? []).flatMap(({ write, threadIds }) => {
    const batch = threadIds.filter((id) => wanted.has(String(id)));
    if (write.transactionId() === undefined || batch.length === 0) return [];
    for (const id of batch) wanted.delete(String(id));
    return [{ threadIds: batch, replaces: write }];
  });
  const rest = threadIds.filter((id) => wanted.has(String(id)));
  const batches: {
    threadIds: readonly string[];
    replaces?: EmailFolderWrite;
  }[] = [...replaced];
  for (let start = 0; start < rest.length; start += FOLDER_BATCH_SIZE)
    batches.push({ threadIds: rest.slice(start, start + FOLDER_BATCH_SIZE) });
  return batches;
}

export async function setEmailMailboxFolderStates(
  threadIds: readonly string[],
  field: SetEmailThreadFolderStatesInput['field'],
  value: boolean,
  options?: FolderStateOptions
): Promise<PromiseSettledResult<void>[]> {
  // Undo and Restore show every thread again at once, not batch by batch,
  // except one Undo cannot predict back: the cache could not read it before
  // the Trash, or the cache will not take what was read, so it stays hidden
  // until its restore is answered rather than show from an older page and
  // drop out again.
  const restoring = field === 'TRASHED' && !value;
  const restorePoint = restoring ? options?.restorePoint : undefined;
  const predictions = restorePoint
    ? predictableThreads(restorePoint)
    : NO_PREDICTIONS;
  const unpredicted = new Set(
    restorePoint
      ? threadIds.map(String).filter((id) => !predictions.has(id))
      : []
  );
  // The others show once the last restore's prediction is queued: a list
  // evaluation made before it still has the Trash's own prediction.
  const predicted = restoring
    ? threadIds.filter((id) => !unpredicted.has(String(id)))
    : [];
  const releasePredicted = emailTrashHoldsOf(predicted);
  const showPredicted = () => releasePredicted(predicted);
  const releaseHeld = emailTrashHoldsOf([...unpredicted]);
  const undoneTrashes = restoring ? emailTrashesOf(threadIds) : [];
  const context = Telemetry.captureContext();
  // The client's exchange routes through this host; they are made together.
  const client = getGraphqlSoupClient();
  const host = getGraphqlCacheHost();
  // Only through the cache's queue: sent on without it, a restore under its
  // Trash's uuid could overtake the Trash.
  const batches = folderBatches(
    threadIds,
    restoring && options?.replaceTrash && host && !host.disabled
      ? options.restorePoint
      : undefined
  );
  const outcomes: {
    batch: readonly string[];
    settled: Promise<PromiseSettledResult<void>[]>;
  }[] = [];
  for (const [index, { threadIds: batch, replaces }] of batches.entries()) {
    const last = index === batches.length - 1;
    let queued!: () => void;
    const inQueue = new Promise<void>((resolve) => {
      queued = resolve;
    });
    const settled = settleBatch(
      batch,
      context.run(() =>
        setEmailMailboxFolderState(
          client,
          host,
          { threadIds: [...batch], field, value },
          context,
          {
            ...options,
            onDispatched: () => {
              queued();
              if (last) options?.onDispatched?.();
            },
            heldUntilAnswered: batch
              .map(String)
              .filter((id) => unpredicted.has(id)),
            releaseHeld,
            onPredictionQueued: restoring && last ? showPredicted : undefined,
            undoneTrashes,
            replaces,
            predictions,
          }
        )
      )
    );
    outcomes.push({ batch, settled });
    // A batch in the cache's queue is replayed by the next tab if this one
    // closes, so the next batch is queued at once rather than after the
    // server answers this one; the queue still runs them in order. Without
    // the queue each batch is sent once the one before it is answered.
    await Promise.race([inQueue, settled]);
  }
  const byThread = new Map<string, PromiseSettledResult<void>>();
  for (const { batch, settled } of outcomes) {
    const results = await settled;
    for (const [at, id] of batch.entries())
      byThread.set(String(id), results[at]);
  }
  // A restore the cache never queued shows them once it is sent or answered.
  showPredicted();
  return threadIds.map(
    (id) =>
      byThread.get(String(id)) ?? {
        status: 'rejected',
        reason: new Error('Mailbox write was not sent'),
      }
  );
}

async function settleBatch(
  batch: readonly string[],
  write: Promise<PromiseSettledResult<void>[]>
): Promise<PromiseSettledResult<void>[]> {
  try {
    return await write;
  } catch (reason) {
    return batch.map(() => ({ status: 'rejected' as const, reason }));
  }
}

/** The returned thread updates local Mail membership. Server-owned lists,
 * including the list-keyed Spam and Trash pages, revalidate after replay too. */
async function setEmailMailboxFolderState(
  client: ReturnType<typeof getGraphqlSoupClient>,
  host: CacheHost | undefined,
  input: SetEmailThreadFolderStatesInput,
  trace: TraceContext,
  {
    restorePoint,
    onDispatched,
    onRestoreRefused,
    onQueuedRestore,
    heldUntilAnswered,
    releaseHeld: releaseFromHolds,
    onPredictionQueued,
    undoneTrashes,
    replaces,
    predictions,
  }: BatchOptions
): Promise<PromiseSettledResult<void>[]> {
  const trashing = input.field === 'TRASHED' && input.value;
  const session = queryAccountSession();
  const restoring = input.field === 'TRASHED' && !input.value;
  const write =
    trashing || restoring
      ? emailFolderWrite(restoring ? replaces?.uuid : undefined)
      : undefined;
  const uuid = write?.uuid;
  if (trashing && write && restorePoint)
    restorePoint.trashes.push({
      write,
      threadIds: input.threadIds.map(String),
    });
  // Taken before the hold hides the rows.
  const shown =
    trashing && restorePoint && host
      ? shownRestoreFields(input.threadIds)
      : undefined;
  const hold =
    write &&
    (trashing
      ? holdEmailTrash(write, input.threadIds)
      : holdEmailRestore(
          write,
          input.threadIds,
          restoredToInbox(restorePoint, input.threadIds)
        ));
  // Listen before sending: a fast replay can settle before "queued" returns.
  const refusal =
    restoring && write && host && (onRestoreRefused || onQueuedRestore)
      ? observeRestoreRefusal(host, write, input.threadIds)
      : undefined;
  // The Trashes it undoes leave their re-read of Mail lists after they
  // commit to this restore, which reads the same lists once answered: theirs
  // is read before the restore is sent and leaves the threads out.
  const rereads =
    restoring && write
      ? leaveEmailTrashRereadsToRestore(undoneTrashes)
      : undefined;
  const releaseHeld =
    restoring && write
      ? onceAnswered(host, write, () => {
          rereads?.stop();
          if (heldUntilAnswered.length > 0) releaseFromHolds(heldUntilAnswered);
        })
      : undefined;
  let queued = false;
  let committed: SetEmailThreadFolderStatesInput['threadIds'] = [];
  try {
    // The hold already hides the rows; read the ones no list shows before
    // the Trash's own prediction takes their Mail membership away.
    if (shown && restorePoint && host)
      await keepTrashRestorePoint(host, restorePoint, input.threadIds, shown);
    const revalidations = getEmailListRevalidations(client).filter(
      ({ document }) => mailListDocuments.has(document)
    );
    const restored = restoring
      ? restorePrediction(input.threadIds, predictions)
      : undefined;
    // A write the cache queued runs before any it queues later. A disabled
    // or retired cache also reports its writes as queued, but sends them on
    // side by side: it is this client's host that must still be enabled.
    const onEnqueued =
      write || onDispatched || onPredictionQueued
        ? ({
            transactionId,
            emailTrashRestore,
          }: OptimisticMutationEnqueued) => {
            // Dispatch can immediately start Undo; its snapshot must be ready
            // before the enqueue receipt releases that wait.
            if (
              trashing &&
              restorePoint &&
              emailTrashRestore &&
              session === queryAccountSession()
            )
              trace.run(() =>
                keepQueuedTrashRestorePoint(
                  restorePoint,
                  input.threadIds,
                  emailTrashRestore
                )
              );
            write?.enqueued(transactionId);
            onPredictionQueued?.();
            if (onDispatched && host && !host.disabled) onDispatched();
          }
        : undefined;
    const result = await client
      .mutation(
        SetEmailThreadFolderStatesDocument,
        { input },
        {
          [TRACE_PARENT_CONTEXT_KEY]: trace,
          ...(restored
            ? optimisticMutationContext(restored, {
                uuid,
                revalidations,
                authorizationEpoch: restorePoint?.authorizationEpoch,
                onEnqueued,
              })
            : { optimisticMutation: { uuid, revalidations, onEnqueued } }),
        }
      )
      .toPromise();
    const disposition = optimisticMutationDispositionOf(result);
    queued = disposition?.kind === 'queued';
    // Admission is the caller's receipt. Replay settles each thread independently.
    if (queued) {
      if (refusal) {
        const settled = reportRestoreRefusal(refusal.refused, onRestoreRefused);
        onQueuedRestore?.(settled);
        fireAndForget(settled, 'email.trash.restore_refusal');
      }
      return input.threadIds.map(() => ({
        status: 'fulfilled',
        value: undefined,
      }));
    }
    if (disposition?.kind === 'permanently-failed') throw disposition.error;
    if (result.error) throw result.error;
    const acknowledged = new Map(
      result.data?.setEmailThreadFolderStates.map((thread) => [
        String(thread.threadId),
        thread,
      ])
    );
    committed = input.threadIds.filter((id) => {
      const thread = acknowledged.get(String(id));
      return thread && !thread.error;
    });
    return input.threadIds.map((id) => {
      const thread = acknowledged.get(String(id));
      if (!thread || thread.error)
        return {
          status: 'rejected',
          reason: new Error(
            thread?.error ?? 'Mailbox write was not acknowledged'
          ),
        };
      return { status: 'fulfilled', value: undefined };
    });
  } finally {
    // A queued write settles through the cache host's mutation settlement.
    if (!queued && hold) hold.settle(committed);
    if (!queued) {
      refusal?.stop();
      // Answered (or refused) without the queue: show the threads now.
      releaseHeld?.();
      // Nor does it read the lists after: read those a Trash left to it.
      if (rereads?.took())
        fireAndForget(refreshEmailLists(), 'email.trash.reread');
    }
  }
}

/** Which threads a queued restore refused. An interrupted write has no answer. */
function observeRestoreRefusal(
  host: CacheHost,
  write: EmailFolderWrite,
  threadIds: SetEmailThreadFolderStatesInput['threadIds']
) {
  const session = queryAccountSession();
  const ids = threadIds.map(String);
  let accepted: ReadonlySet<string> | undefined;
  let resolve!: (refused: readonly string[] | undefined) => void;
  const refused = new Promise<readonly string[] | undefined>((finish) => {
    resolve = finish;
  });
  return createRoot((dispose) => {
    const finish = (result?: readonly string[]) => {
      unsubscribeSettlement();
      unsubscribeGeneration();
      unsubscribeAcknowledged();
      dispose();
      resolve(queryAccountSession() === session ? result : undefined);
    };
    // The answer names the threads it accepted; the settlement follows it.
    const unsubscribeAcknowledged = onEmailTrashAcknowledged(
      (acknowledgement) =>
        write.own(acknowledgement, (answer) => {
          accepted = new Set(answer.threadIds);
        })
    );
    const unsubscribeSettlement = host.onMutationSettled((settlement) =>
      write.own(settlement, ({ status }) => {
        if (status === 'permanently-failed') finish(ids);
        else if (status === 'committed')
          finish(accepted ? ids.filter((id) => !accepted?.has(id)) : []);
        else finish();
      })
    );
    const unsubscribeGeneration = host.onCacheGenerationChanged((change) => {
      if (change.queue === 'reset') finish();
    });
    createComputed(() => {
      const currentHost = getGraphqlCacheHost();
      if (
        queryAccountSession() !== session ||
        (currentHost !== host && !host.paused)
      )
        finish();
    });
    return { refused, stop: () => finish() };
  });
}

/** Runs `answered` once the restore is answered, however it ends, if the
 * queue resets, or after a Trash hold's own time, so a restore waiting
 * offline never keeps threads hidden for good. Listens before sending: a
 * fast replay can settle before "queued" returns. */
function onceAnswered(
  host: CacheHost | undefined,
  write: EmailFolderWrite,
  answered: () => void
): () => void {
  let released = false;
  let unsubscribeSettlement: (() => void) | undefined;
  let unsubscribeGeneration: (() => void) | undefined;
  const release = () => {
    if (released) return;
    released = true;
    unsubscribeSettlement?.();
    unsubscribeGeneration?.();
    clearTimeout(cap);
    answered();
  };
  const cap = setTimeout(release, EMAIL_TRASH_HOLD_MS);
  unsubscribeSettlement = host?.onMutationSettled((settlement) =>
    write.own(settlement, release)
  );
  unsubscribeGeneration = host?.onCacheGenerationChanged((change) => {
    if (change.queue === 'reset') release();
  });
  return release;
}

async function reportRestoreRefusal(
  refused: Promise<readonly string[] | undefined>,
  onRefused: (() => void) | undefined
): Promise<boolean> {
  const result = await refused;
  if (result?.length) onRefused?.();
  return result?.length === 0;
}

/** Each thread a mounted Mail list shows from the cache, as the list renders
 * it, by id. */
function shownRestoreFields(
  threadIds: SetEmailThreadFolderStatesInput['threadIds']
): ReadonlyMap<string, EmailTrashRestoreFieldsFragment> {
  const shown = new Map<string, EmailTrashRestoreFieldsFragment>();
  for (const id of threadIds.map(String)) {
    const record = shownGraphqlSoupRecord(`GraphqlSoupEmailThread:${id}`);
    if (record && carriesRestoreFields(record))
      shown.set(id, restoreFieldsOf(record));
  }
  return shown;
}

function carriesRestoreFields(
  record: object
): record is EmailTrashRestoreFieldsFragment {
  return (
    '__typename' in record &&
    record.__typename === 'GraphqlSoupEmailThread' &&
    'id' in record &&
    RESTORE_FIELDS.every((field) => Reflect.get(record, field) !== undefined)
  );
}

function restoreFieldsOf(
  thread: EmailTrashRestoreFieldsFragment
): EmailTrashRestoreFieldsFragment {
  // A list's preview selection has no `__typename`.
  const preview = (
    message: EmailTrashRestoreFieldsFragment['mailAllPreview']
  ) =>
    message && {
      __typename: 'GraphqlMailPreviewMessage' as const,
      id: message.id,
    };
  return {
    __typename: thread.__typename,
    id: thread.id,
    cacheProjection: thread.cacheProjection,
    inboxVisible: thread.inboxVisible,
    isSignal: thread.isSignal,
    latestInboundMessageTs: thread.latestInboundMessageTs,
    latestNonSpamMessageTs: thread.latestNonSpamMessageTs,
    latestOutboundMessageTs: thread.latestOutboundMessageTs,
    mailAllPreview: preview(thread.mailAllPreview),
    mailDraftPreview: preview(thread.mailDraftPreview),
    mailSentPreview: preview(thread.mailSentPreview),
  };
}

/** The enqueue turn can read a row whose earlier bounded read timed out.
 * Its owner generation is evidence; never restamp previously copied fields,
 * or call it a pre-Trash rendered row for the immediate-Undo shortcut. */
function keepQueuedTrashRestorePoint(
  restorePoint: EmailTrashRestorePoint,
  threadIds: readonly (string | number)[],
  snapshot: EmailTrashRestoreSnapshot
): void {
  const authority = crmSnapshotAuthorization();
  if (
    !cacheSessionGeneration.confirmed() ||
    authority.paused ||
    snapshot.generation !== authority.epoch
  )
    return;
  if (restorePoint.threads.size === 0)
    restorePoint.authorizationEpoch = snapshot.generation;
  if (restorePoint.authorizationEpoch !== snapshot.generation) return;
  const wanted = new Set(threadIds.map(String));
  const span = Telemetry.span('email.trash.restore_point.enqueue');
  try {
    let kept = 0;
    for (const { record, recordKey } of snapshot.records) {
      if (
        !record ||
        typeof record !== 'object' ||
        !carriesRestoreFields(record) ||
        !wanted.has(String(record.id)) ||
        recordKey !== `GraphqlSoupEmailThread:${record.id}` ||
        restorePoint.threads.has(String(record.id))
      )
        continue;
      restorePoint.threads.set(String(record.id), restoreFieldsOf(record));
      kept += 1;
    }
    span.setAttr('email.thread_count', threadIds.length);
    span.setAttr('email.restore_point.from_enqueue', kept);
  } finally {
    span.end();
  }
}

/** Keeps the threads a list shows as it shows them, and reads the others
 * from the cache. */
function keepTrashRestorePoint(
  host: CacheHost,
  restorePoint: EmailTrashRestorePoint,
  threadIds: SetEmailThreadFolderStatesInput['threadIds'],
  shown: ReadonlyMap<string, EmailTrashRestoreFieldsFragment>
): Promise<void> {
  const authority = crmSnapshotAuthorization();
  if (authority.paused) return Promise.resolve();
  // Batches read under another authority are left out, not mixed in.
  restorePoint.authorizationEpoch ??= authority.epoch;
  if (restorePoint.authorizationEpoch !== authority.epoch)
    return Promise.resolve();
  return Telemetry.span('email.trash.restore_point', async (span) => {
    span.setAttr('email.thread_count', threadIds.length);
    for (const [id, thread] of shown) {
      restorePoint.threads.set(id, thread);
      restorePoint.listed.add(id);
    }
    span.setAttr('email.restore_point.from_list', shown.size);
    const unshown = threadIds.map(String).filter((id) => !shown.has(id));
    let fromCache = 0;
    try {
      // The Trash is not durable until it is queued, so it never waits long.
      const records =
        unshown.length === 0
          ? { records: [] }
          : await withinBudget(
              readRecordsByKeys(
                host,
                TRASH_RESTORE_SELECTION,
                unshown.map((id) => `GraphqlSoupEmailThread:${id}`)
              ),
              RESTORE_POINT_BUDGET_MS
            );
      span.setAttr('email.restore_point.late', !records);
      for (const { record } of records?.records ?? [])
        restorePoint.threads.set(record.id, record);
      fromCache = records?.records.length ?? 0;
    } catch (error: unknown) {
      // Without it Undo shows the threads again once the restore is answered.
      console.error('Reading the threads before a Trash failed', error);
    }
    span.setAttr('email.restore_point.from_cache', fromCache);
    span.setAttr('email.restore_point.kept', shown.size + fromCache);
  });
}

/** The threads a restore can predict back: none before the cache owner's
 * generation is confirmed here, nor from a restore point read under a
 * generation that is no longer current, as when the owner's generation was
 * confirmed after the Trash began. The cache's queue drops a prediction
 * stamped with any generation but its own, so the Trash's prediction would
 * keep the thread out of the cache's lists until the restore is answered.
 * Once confirmed, the generation changes only in a session transition (a
 * new account, or a change of CRM access). One that lands between Undo
 * showing a thread and its Trash being queued, a cache read at most, still
 * drops the thread from the lists until the restore is answered. */
function predictableThreads(
  restorePoint: EmailTrashRestorePoint
): RestorePredictions {
  const authority = crmSnapshotAuthorization();
  const current =
    cacheSessionGeneration.confirmed() &&
    !authority.paused &&
    restorePoint.authorizationEpoch === authority.epoch;
  return current ? restorePoint.threads : NO_PREDICTIONS;
}

/** Undo predicts each thread back to its Mail membership before the Trash;
 * the server's answer settles a thread it puts elsewhere. */
function restorePrediction(
  threadIds: SetEmailThreadFolderStatesInput['threadIds'],
  threads: RestorePredictions
) {
  if (!threadIds.some((id) => threads.has(String(id)))) return undefined;
  return {
    setEmailThreadFolderStates: threadIds.map((id) => {
      const threadId = String(id);
      return {
        threadId,
        error: null,
        effect: restoredThread(threads.get(threadId)) ?? {
          __typename: 'GraphqlSoupEmailThread' as const,
          id: threadId,
        },
      };
    }),
  };
}

/**
 * The thread as it was before the Trash, less what the Mail projection reads
 * as a sort cleared: a predicted empty inbox time, or a capsule without an
 * outbound time, leaves the thread's Mail facts unknown, so it would list only
 * while a server page still does.
 */
function restoredThread(thread: EmailTrashRestoreFieldsFragment | undefined) {
  if (!thread) return undefined;
  const {
    cacheProjection,
    latestInboundMessageTs,
    latestOutboundMessageTs,
    ...restored
  } = thread;
  return {
    ...restored,
    ...(latestInboundMessageTs ? { latestInboundMessageTs } : {}),
    ...(latestOutboundMessageTs && cacheProjection
      ? { latestOutboundMessageTs, cacheProjection }
      : {}),
  };
}
