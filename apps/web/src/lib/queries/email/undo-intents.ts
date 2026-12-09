import { fireAndForget } from '@core/util/fireAndForget';
import { createUserScopedStorage } from '@core/util/userScopedStorage';
import { getGraphqlCacheHost } from '@service-storage/graphql-soup';
import { createEffect, createRoot } from 'solid-js';
import { z } from 'zod';
import { currentQueryAccount } from '../auth/account-scope';
import {
  type EmailTrashRestorePoint,
  emailTrashRestorePoint,
  setEmailMailboxFolderStates,
} from './mailbox-state';
import { emailFolderWrite } from './trash-visibility';

/** An Undo left over longer than this is no longer what the person wants. */
const EMAIL_UNDO_REPLAY_MS = 24 * 60 * 60 * 1000;

const storedUndos = z.object({
  version: z.literal(1),
  undos: z.array(
    z.object({
      id: z.string(),
      at: z.number(),
      /** Every Trash was in the cache's queue or sent without it. */
      dispatched: z.boolean(),
      trashes: z.array(
        z.object({
          uuid: z.string(),
          threadIds: z.array(z.string()),
          queued: z.boolean(),
        })
      ),
    })
  ),
});
type StoredUndo = z.infer<typeof storedUndos>['undos'][number];

const storage = createUserScopedStorage('email-trash-undo');

function readUndos(accountId: string): StoredUndo[] {
  const raw = storage.read(accountId);
  if (raw === null) return [];
  try {
    const parsed = storedUndos.safeParse(JSON.parse(raw));
    if (!parsed.success) return [];
    const since = Date.now() - EMAIL_UNDO_REPLAY_MS;
    return parsed.data.undos.filter((undo) => undo.at > since);
  } catch {
    return [];
  }
}

function writeUndos(accountId: string, undos: StoredUndo[]) {
  storage.write(accountId, JSON.stringify({ version: 1, undos }));
}

export type EmailUndoIntent = {
  /** Every Trash is in the cache's queue now, or was sent without it. */
  dispatched: () => void;
  /** The restore is in the queue, answered, or no longer wanted. */
  forget: () => void;
  /** The cache's queue, paused since a Trash went in, still holds it: the
   * Undo stays on the device and its restore goes in behind the Trash once
   * the queue is back. */
  replayWhenQueued: () => void;
};

/** Keeps an Undo on this device until its restore is in the cache's queue:
 * a tab that closes first (its restore waiting behind slow cache work)
 * restores the threads when the app next starts. */
export function rememberEmailUndo(
  restorePoint: EmailTrashRestorePoint
): EmailUndoIntent {
  const accountId = currentQueryAccount()?.userId;
  const id = crypto.randomUUID();
  let done = false;
  let dispatched = false;
  const save = () => {
    if (!accountId) return;
    const others = readUndos(accountId).filter((undo) => undo.id !== id);
    writeUndos(
      accountId,
      done
        ? others
        : [
            ...others,
            {
              id,
              at: Date.now(),
              dispatched,
              trashes: restorePoint.trashes.map(({ write, threadIds }) => ({
                uuid: write.uuid,
                threadIds: [...threadIds],
                queued: write.transactionId() !== undefined,
              })),
            },
          ]
    );
  };
  save();
  return {
    dispatched: () => {
      dispatched = true;
      save();
    },
    forget: () => {
      if (done) return;
      done = true;
      save();
    },
    replayWhenQueued: () => {
      if (done) return;
      done = true;
      if (accountId) replayWhenQueued(accountId);
    },
  };
}

const awaitingQueue = new Set<string>();

/** Replays the account's Undos once the cache's queue can be read. */
function replayWhenQueued(accountId: string) {
  if (awaitingQueue.has(accountId)) return;
  awaitingQueue.add(accountId);
  createRoot((dispose) => {
    createEffect(() => {
      if (!getGraphqlCacheHost()?.inspectMutations) return;
      dispose();
      awaitingQueue.delete(accountId);
      if (currentQueryAccount()?.userId !== accountId) return;
      fireAndForget(replayEmailUndos(accountId), 'email.trash.undo_replay');
    });
  });
}

const restoreQueued = (variables: Record<string, unknown>) => {
  const { input } = variables;
  return (
    typeof input === 'object' &&
    input !== null &&
    'value' in input &&
    input.value === false
  );
};

/** Sends the restores of Undos a closed or paused tab left: under the
 * Trash's uuid when the Trash is still queued, so the queue drops it if it
 * was never sent, and on its own when the Trash went through the queue or
 * was sent without it. A Trash the tab closed on before it was sent left
 * nothing to restore. An Undo whose Trash went into the queue waits until
 * the queue can be read, and each Undo stays until its threads are restored. */
export function replayEmailUndos(accountId: string): Promise<void> {
  const previous = replays.get(accountId) ?? Promise.resolve();
  const replay = previous
    .catch(() => {})
    .then(() => replayStoredUndos(accountId))
    .finally(() => {
      if (replays.get(accountId) === replay) replays.delete(accountId);
    });
  replays.set(accountId, replay);
  return replay;
}

/** One replay at a time per account: a later one reads what the earlier
 * left. */
const replays = new Map<string, Promise<void>>();

async function replayStoredUndos(accountId: string): Promise<void> {
  const undos = readUndos(accountId);
  if (undos.length === 0) return;
  const host = getGraphqlCacheHost();
  const readable = host?.inspectMutations !== undefined;
  const ready = readable
    ? undos
    : undos.filter((undo) => !undo.trashes.some((trash) => trash.queued));
  if (ready.length < undos.length) replayWhenQueued(accountId);
  const queue = readable ? ((await host?.inspectMutations?.()) ?? []) : [];
  const restorePoint = emailTrashRestorePoint();
  const restoring = new Map<string, string[]>();
  for (const undo of ready) {
    const threadIds: string[] = [];
    for (const trash of undo.trashes) {
      const pending = queue.find(
        (mutation) =>
          mutation.uuid === trash.uuid &&
          !mutation.superseded &&
          mutation.operationName === 'SetEmailThreadFolderStates'
      );
      if (pending && restoreQueued(pending.variables)) continue;
      if (pending) {
        const write = emailFolderWrite(trash.uuid);
        write.enqueued(pending.transactionId);
        restorePoint.trashes.push({ write, threadIds: trash.threadIds });
      } else if (!trash.queued && !undo.dispatched) continue;
      threadIds.push(...trash.threadIds);
    }
    restoring.set(undo.id, threadIds);
  }
  const threadIds = [...new Set([...restoring.values()].flat())];
  const outcomes =
    threadIds.length > 0
      ? await setEmailMailboxFolderStates(threadIds, 'TRASHED', false, {
          restorePoint,
          replaceTrash: true,
        })
      : [];
  const restored = new Set(
    threadIds.filter((_, index) => outcomes[index]?.status === 'fulfilled')
  );
  const finished = new Set(
    [...restoring]
      .filter(([, ids]) => ids.every((threadId) => restored.has(threadId)))
      .map(([id]) => id)
  );
  writeUndos(
    accountId,
    readUndos(accountId).filter((undo) => !finished.has(undo.id))
  );
}
