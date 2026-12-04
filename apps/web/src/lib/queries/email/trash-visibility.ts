import { onEmailTrashAcknowledged } from '@service-storage/email-mailbox-effects-exchange';
import { deferEmailThreadDeletions } from '@service-storage/email-restore-deletions';
import { getGraphqlCacheHost } from '@service-storage/graphql-soup';
import { ReactiveMap } from '@solid-primitives/map';
import { createMemo, createSignal } from 'solid-js';
import { queryAccountSession } from '../auth/account-scope';

/** How long a committed Trash keeps hiding its threads, as long as a feed
 * insert waits out reads issued before it (`FEED_INSERT_GRACE_MS`). */
export const EMAIL_TRASH_HOLD_MS = 30_000;

type ThreadId = string | number;
type Hold = {
  session: number;
  keys: readonly string[];
  release: () => void;
  write: EmailFolderWrite;
  /** A restore's threads that count as in the inbox whatever their records
   * say, until it is answered, the hold ends unanswered, or a Done takes
   * them out. */
  inbox?: readonly string[];
};
type QueueEvent = { mutationUuid?: string; transactionId?: string };

/** One Trash or restore as the cache's queue names it. An Undo's restore
 * takes the uuid of the Trash it undoes, so that the queue drops a Trash it
 * has not sent yet, and one uuid then names both writes. An event is this
 * write's own under its own transaction, which the queue gives it when it is
 * queued; an event under another transaction that comes before then waits
 * for it. An event without a transaction (an answer sent without the queue)
 * is matched by uuid. */
export type EmailFolderWrite = {
  readonly uuid: string;
  transactionId: () => string | undefined;
  enqueued: (transactionId: string | undefined) => void;
  own: <Event extends QueueEvent>(
    event: Event,
    handle: (event: Event) => void
  ) => void;
};

export function emailFolderWrite(
  uuid: string = crypto.randomUUID()
): EmailFolderWrite {
  const [transactionId, setTransactionId] = createSignal<string>();
  const waiting: (() => void)[] = [];
  return {
    uuid,
    transactionId,
    enqueued: (queued) => {
      if (transactionId() !== undefined || queued === undefined) return;
      setTransactionId(queued);
      for (const replay of waiting.splice(0)) replay();
    },
    own: (event, handle) => {
      if (event.mutationUuid !== uuid) return;
      if (
        event.transactionId === undefined ||
        event.transactionId === transactionId()
      )
        handle(event);
      else if (transactionId() === undefined)
        waiting.push(() => {
          if (event.transactionId === transactionId()) handle(event);
        });
    },
  };
}

export type EmailTrashHold = {
  /** The Trash committed for these threads; the others show again. A later
   * call with the server's per-thread answer narrows an earlier one. */
  settle: (committed: readonly ThreadId[]) => void;
  release: () => void;
};

const holds = new ReactiveMap<string, Hold>();
const restoreHolds = new ReactiveMap<string, Hold>();

const threadKey = (id: ThreadId) => `GraphqlSoupEmailThread:${id}`;

function heldKeys(from: ReactiveMap<string, Hold>): ReadonlySet<string> {
  const session = queryAccountSession();
  return new Set(
    [...from.values()]
      .filter((hold) => hold.session === session)
      .flatMap((hold) => hold.keys)
  );
}

export function pendingEmailTrashKeys(): ReadonlySet<string> {
  return heldKeys(holds);
}

/** Threads a restore is bringing back to Mail. */
export function restoredEmailKeys(): ReadonlySet<string> {
  return heldKeys(restoreHolds);
}

/** Threads a restore is bringing back to the inbox whose records can still
 * say they left it: an Undo made before the cache queued its Trash still has
 * that Trash's prediction to land, after the Undo showed them again. */
export function emailRestoresKeptInInbox(): ReadonlySet<string> {
  const session = queryAccountSession();
  return new Set(
    [...restoreHolds.values()]
      .filter((hold) => hold.session === session)
      .flatMap((hold) => hold.inbox ?? [])
  );
}

/** Shows a thread a restore is bringing back to the inbox as not done until
 * the restore is answered, so Mail's inbox views, filters and actions treat
 * it as the Undo left it. */
export function createEmailRestoreInboxProjection() {
  const kept = createMemo(emailRestoresKeptInInbox);
  return <Entity extends { id: string; done?: boolean }>(
    entity: Entity
  ): Entity =>
    entity.done === true && kept().has(entity.id)
      ? { ...entity, done: false }
      : entity;
}

/** A Done takes these threads out of the inbox again. The restores bringing
 * them back hold them as before otherwise: their Trash's deletion still waits
 * for the restore's answer. Returns a function that gives the threads whose
 * Done was refused back to the holds this call took them from, as long as
 * nothing has changed those holds since (an answer, a narrowing or a newer
 * Done). */
export function noteEmailThreadsDone(
  threadIds: readonly ThreadId[]
): (refused: readonly ThreadId[]) => void {
  const done = new Set(threadIds.map(String));
  const taken: { uuid: string; hold: Hold; ids: readonly string[] }[] = [];
  for (const [uuid, hold] of [...restoreHolds]) {
    const ids = hold.inbox?.filter((id) => done.has(id)) ?? [];
    if (ids.length === 0) continue;
    const narrowed = {
      ...hold,
      inbox: hold.inbox?.filter((id) => !done.has(id)),
    };
    restoreHolds.set(uuid, narrowed);
    taken.push({ uuid, hold: narrowed, ids });
  }
  return (refused) => {
    const back = new Set(refused.map(String));
    for (const { uuid, hold, ids } of taken) {
      const returned = ids.filter((id) => back.has(id));
      if (returned.length === 0 || restoreHolds.get(uuid) !== hold) continue;
      restoreHolds.set(uuid, {
        ...hold,
        inbox: [...(hold.inbox ?? []), ...returned],
      });
    }
  };
}

/** Threads an Undo is bringing back whose restore is not in the cache's
 * queue yet: the cache's lists can still leave them out. */
export function unqueuedRestoreKeys(): ReadonlySet<string> {
  const session = queryAccountSession();
  return new Set(
    [...restoreHolds.values()]
      .filter(
        (hold) =>
          hold.session === session && hold.write.transactionId() === undefined
      )
      .flatMap((hold) => hold.keys)
  );
}

/** For a later release of threads from the holds hiding them now: a Trash
 * of them made in between keeps hiding them. */
export function emailTrashHoldsOf(
  threadIds: readonly ThreadId[]
): (released: readonly ThreadId[]) => void {
  const uuids = emailTrashesOf(threadIds).map((write) => write.uuid);
  return (released) => releaseFrom(uuids, released);
}

/** The Trashes hiding any of these threads now. */
export function emailTrashesOf(
  threadIds: readonly ThreadId[]
): EmailFolderWrite[] {
  const keys = new Set(threadIds.map(threadKey));
  return [...holds.values()]
    .filter((hold) => hold.keys.some((key) => keys.has(key)))
    .map((hold) => hold.write);
}

function releaseFrom(
  uuids: readonly string[],
  threadIds: readonly ThreadId[],
  from = holds
) {
  const restored = new Set(threadIds.map(threadKey));
  for (const uuid of uuids) {
    const hold = from.get(uuid);
    if (!hold) continue;
    const keys = hold.keys.filter((key) => !restored.has(key));
    if (keys.length === hold.keys.length) continue;
    if (keys.length === 0) hold.release();
    else
      from.set(uuid, {
        ...hold,
        keys,
        inbox: hold.inbox?.filter((id) => !restored.has(threadKey(id))),
      });
  }
}

/** Hide threads from Mail lists while their Trash is pending and for a while
 * after it commits: an inbox page read issued before the write committed, or
 * answered by a replica behind it, lands after the settlement and would put
 * the rows back until the next read. */
export function holdEmailTrash(
  write: EmailFolderWrite,
  threadIds: readonly ThreadId[]
): EmailTrashHold {
  const { uuid } = write;
  // A newer Trash takes the threads out of Mail again.
  releaseFrom([...restoreHolds.keys()], threadIds, restoreHolds);
  const host = getGraphqlCacheHost();
  let released = false;
  let answered = false;
  let expiry: ReturnType<typeof setTimeout> | undefined;
  const release = () => {
    if (released) return;
    released = true;
    unsubscribeSettlement?.();
    unsubscribeGeneration?.();
    unsubscribeAcknowledged();
    clearTimeout(expiry);
    holds.delete(uuid);
  };
  holds.set(uuid, {
    session: queryAccountSession(),
    keys: threadIds.map(threadKey),
    release,
    write,
  });

  const settle = (committed: readonly ThreadId[]) => {
    if (released) return;
    const hold = holds.get(uuid);
    const kept = new Set(committed.map(threadKey));
    const keys = hold?.keys.filter((key) => kept.has(key)) ?? [];
    if (!hold || keys.length === 0) {
      release();
      return;
    }
    if (keys.length < hold.keys.length) holds.set(uuid, { ...hold, keys });
    expiry ??= setTimeout(release, EMAIL_TRASH_HOLD_MS);
  };

  // A Trash its Undo replaced settles as superseded: one never sent shows
  // its threads again, and one the server answered keeps them as committed.
  const unsubscribeSettlement = host?.onMutationSettled((settlement) =>
    write.own(settlement, ({ status }) => {
      if (status === 'committed') settle(threadIds);
      else if (status !== 'superseded' || !answered) release();
    })
  );
  const unsubscribeGeneration = host?.onCacheGenerationChanged((change) => {
    if (change.queue === 'reset') release();
  });
  // A replayed Trash learns its per-thread answer here, not from settlement.
  const unsubscribeAcknowledged = onEmailTrashAcknowledged((acknowledgement) =>
    write.own(acknowledgement, (answer) => {
      answered = true;
      settle(answer.threadIds);
    })
  );
  return { settle, release };
}

/** Keep Mail lists from dropping threads a restore brings back, while it is
 * pending and for a Trash hold's time after it is answered. Until then a
 * server page read before the restore, a cache evaluation made before its
 * commit, or the Trash's own realtime deletion can still leave them out. The
 * hold shows no row by itself: a list keeps whichever of its sources shows a
 * held thread. A failed or refused restore, a queue reset before the answer
 * and a newer Trash end it at once, and a restore not answered within a
 * Trash hold's time ends it then. Until it is answered, the threads of
 * `toInbox`, those it brings back to the inbox, count as there whatever their
 * records say (`createEmailRestoreInboxProjection`). */
export function holdEmailRestore(
  write: EmailFolderWrite,
  threadIds: readonly ThreadId[],
  toInbox: readonly ThreadId[] = []
): EmailTrashHold {
  const { uuid } = write;
  const host = getGraphqlCacheHost();
  const session = queryAccountSession();
  let released = false;
  let answered = false;
  let expiry: ReturnType<typeof setTimeout> | undefined;
  const rechecks: (() => void)[] = [];
  const recheckAll = () => {
    for (const recheck of rechecks.splice(0)) recheck();
  };
  const stopListening = () => {
    unsubscribeSettlement?.();
    unsubscribeGeneration?.();
    unsubscribeAcknowledged();
  };
  const release = () => {
    if (released) return;
    released = true;
    stopListening();
    stopDeferring();
    clearTimeout(expiry);
    restoreHolds.delete(uuid);
    recheckAll();
  };
  restoreHolds.set(uuid, {
    session,
    keys: threadIds.map(threadKey),
    release,
    write,
    inbox: toInbox.map(String),
  });

  // A restore whose answer never reaches this tab (its cache host retired
  // first) must not hold its threads for good.
  expiry = setTimeout(release, EMAIL_TRASH_HOLD_MS);

  const settle = (committed: readonly ThreadId[]) => {
    if (released) return;
    const firstAnswer = !answered;
    answered = true;
    const hold = restoreHolds.get(uuid);
    const kept = new Set(committed.map(threadKey));
    const keys = hold?.keys.filter((key) => kept.has(key)) ?? [];
    if (!hold || keys.length === 0) {
      release();
      return;
    }
    // Answered, the restore's own prediction or answer is in the cache, so a
    // record that says a thread left the inbox is current from now on.
    if (firstAnswer || keys.length < hold.keys.length)
      restoreHolds.set(uuid, { ...hold, keys, inbox: [] });
    if (firstAnswer) {
      clearTimeout(expiry);
      expiry = setTimeout(release, EMAIL_TRASH_HOLD_MS);
    }
    recheckAll();
  };
  const answer = (committed: readonly ThreadId[]) => {
    stopListening();
    settle(committed);
  };

  // Its Trash's deletion can reach the cache after the restore's own write.
  const stopDeferring = deferEmailThreadDeletions((threadId, recheck) => {
    if (queryAccountSession() !== session) return false;
    if (!restoreHolds.get(uuid)?.keys.includes(threadKey(threadId)))
      return false;
    if (answered) recheck();
    else rechecks.push(recheck);
    return true;
  });
  const unsubscribeSettlement = host?.onMutationSettled((settlement) =>
    write.own(settlement, ({ status }) => {
      if (status === 'committed') answer(threadIds);
      else release();
    })
  );
  const unsubscribeGeneration = host?.onCacheGenerationChanged((change) => {
    if (change.queue === 'reset') release();
  });
  // A replayed restore learns its per-thread answer here; its settlement follows.
  const unsubscribeAcknowledged = onEmailTrashAcknowledged((acknowledgement) =>
    write.own(acknowledgement, (answer) => settle(answer.threadIds))
  );
  return { settle: answer, release };
}
