import { createUserScopedStorage } from '@core/util/userScopedStorage';
import { getGraphqlCacheHost } from '@service-storage/graphql-soup';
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
  /** The Trash is in the cache's queue now, or was sent on without it. */
  queued: () => void;
  /** The restore is in the queue, answered, or no longer wanted. */
  forget: () => void;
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
    queued: save,
    forget: () => {
      done = true;
      save();
    },
  };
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

/** Sends the restores of Undos a closed tab left: under the Trash's uuid
 * when the Trash is still queued, so the queue drops it if it was never
 * sent, and on its own when the Trash was queued at Undo and has gone since.
 * A Trash that never reached the queue left nothing to restore. */
export async function replayEmailUndos(accountId: string): Promise<void> {
  const undos = readUndos(accountId);
  if (undos.length === 0) return;
  const host = getGraphqlCacheHost();
  const queue = (await host?.inspectMutations?.()) ?? [];
  const restorePoint = emailTrashRestorePoint();
  const threadIds: string[] = [];
  for (const { trashes } of undos)
    for (const trash of trashes) {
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
      } else if (!trash.queued) continue;
      threadIds.push(...trash.threadIds);
    }
  try {
    if (threadIds.length > 0)
      await setEmailMailboxFolderStates(threadIds, 'TRASHED', false, {
        restorePoint,
        replaceTrash: true,
      });
  } finally {
    const replayed = new Set(undos.map((undo) => undo.id));
    writeUndos(
      accountId,
      readUndos(accountId).filter((undo) => !replayed.has(undo.id))
    );
  }
}
