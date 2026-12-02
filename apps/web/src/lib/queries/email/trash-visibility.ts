import { onEmailTrashAcknowledged } from '@service-storage/email-mailbox-effects-exchange';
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

const threadKey = (id: ThreadId) => `GraphqlSoupEmailThread:${id}`;

export function pendingEmailTrashKeys(): ReadonlySet<string> {
  const session = queryAccountSession();
  return new Set(
    [...holds.values()]
      .filter((hold) => hold.session === session)
      .flatMap((hold) => hold.keys)
  );
}

/** Undo and Restore bring the threads back at once. */
export function releaseEmailTrashHolds(threadIds: readonly ThreadId[]) {
  releaseFrom([...holds.keys()], threadIds);
}

/** For a later release of threads from the holds hiding them now: a Trash
 * of them made in between keeps hiding them. */
export function emailTrashHoldsOf(
  threadIds: readonly ThreadId[]
): (released: readonly ThreadId[]) => void {
  const keys = new Set(threadIds.map(threadKey));
  const uuids = [...holds]
    .filter(([, hold]) => hold.keys.some((key) => keys.has(key)))
    .map(([uuid]) => uuid);
  return (released) => releaseFrom(uuids, released);
}

function releaseFrom(uuids: readonly string[], threadIds: readonly ThreadId[]) {
  const restored = new Set(threadIds.map(threadKey));
  for (const uuid of uuids) {
    const hold = holds.get(uuid);
    if (!hold) continue;
    const keys = hold.keys.filter((key) => !restored.has(key));
    if (keys.length === hold.keys.length) continue;
    if (keys.length === 0) hold.release();
    else holds.set(uuid, { ...hold, keys });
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
