import { onEmailTrashAcknowledged } from '@service-storage/email-mailbox-effects-exchange';
import { deferEmailThreadDeletions } from '@service-storage/email-restore-deletions';
import { getGraphqlCacheHost } from '@service-storage/graphql-soup';
import { ReactiveMap } from '@solid-primitives/map';
import { queryAccountSession } from '../auth/account-scope';

/** How long a committed Trash keeps hiding its threads, as long as a feed
 * insert waits out reads issued before it (`FEED_INSERT_GRACE_MS`). */
export const EMAIL_TRASH_HOLD_MS = 30_000;

type ThreadId = string | number;
type Hold = { session: number; keys: readonly string[]; release: () => void };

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

/** For a later release of threads from the holds hiding them now: a Trash
 * of them made in between keeps hiding them. */
export function emailTrashHoldsOf(
  threadIds: readonly ThreadId[]
): (released: readonly ThreadId[]) => void {
  const uuids = emailTrashUuidsOf(threadIds);
  return (released) => releaseFrom(uuids, released);
}

/** The Trashes hiding any of these threads now, by mutation uuid. */
export function emailTrashUuidsOf(threadIds: readonly ThreadId[]): string[] {
  const keys = new Set(threadIds.map(threadKey));
  return [...holds]
    .filter(([, hold]) => hold.keys.some((key) => keys.has(key)))
    .map(([uuid]) => uuid);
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
    else from.set(uuid, { ...hold, keys });
  }
}

/** Hide threads from Mail lists while their Trash is pending and for a while
 * after it commits: an inbox page read issued before the write committed, or
 * answered by a replica behind it, lands after the settlement and would put
 * the rows back until the next read. */
export function holdEmailTrash(
  uuid: string,
  threadIds: readonly ThreadId[]
): EmailTrashHold {
  // A newer Trash takes the threads out of Mail again.
  releaseFrom([...restoreHolds.keys()], threadIds, restoreHolds);
  const host = getGraphqlCacheHost();
  let released = false;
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

  const unsubscribeSettlement = host?.onMutationSettled((settlement) => {
    if (settlement.mutationUuid !== uuid) return;
    if (settlement.status === 'committed') settle(threadIds);
    else release();
  });
  const unsubscribeGeneration = host?.onCacheGenerationChanged((change) => {
    if (change.queue === 'reset') release();
  });
  // A replayed Trash learns its per-thread answer here, not from settlement.
  const unsubscribeAcknowledged = onEmailTrashAcknowledged((answer) => {
    if (answer.mutationUuid === uuid) settle(answer.threadIds);
  });
  return { settle, release };
}

/** Keep Mail lists from dropping threads a restore brings back, while it is
 * pending and for a Trash hold's time after it is answered. Until then a
 * server page read before the restore, a cache evaluation made before its
 * commit, or the Trash's own realtime deletion can still leave them out. The
 * hold shows no row by itself: a list keeps whichever of its sources shows a
 * held thread. A failed or refused restore, a queue reset before the answer
 * and a newer Trash end it at once, and a restore not answered within a
 * Trash hold's time ends it then. */
export function holdEmailRestore(
  uuid: string,
  threadIds: readonly ThreadId[]
): EmailTrashHold {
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
    if (keys.length < hold.keys.length)
      restoreHolds.set(uuid, { ...hold, keys });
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
  const unsubscribeSettlement = host?.onMutationSettled((settlement) => {
    if (settlement.mutationUuid !== uuid) return;
    if (settlement.status === 'committed') answer(threadIds);
    else release();
  });
  const unsubscribeGeneration = host?.onCacheGenerationChanged((change) => {
    if (change.queue === 'reset') release();
  });
  // A replayed restore learns its per-thread answer here; its settlement follows.
  const unsubscribeAcknowledged = onEmailTrashAcknowledged(
    (acknowledgement) => {
      if (acknowledgement.mutationUuid === uuid)
        settle(acknowledgement.threadIds);
    }
  );
  return { settle: answer, release };
}
