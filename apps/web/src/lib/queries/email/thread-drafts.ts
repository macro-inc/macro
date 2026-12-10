import type { ApiMessage } from '@service-email/generated/schemas';
import { err, ok, type Result, ResultAsync } from 'neverthrow';
import { draftQueueActive } from './draft-queue';
import {
  isDiscardableLocalDraft,
  localDraftRowId,
} from './local-draft-entities';
import { listLocalDrafts } from './local-drafts';
import { fetchAndCacheThread } from './thread';

/** A draft in a thread that can be discarded without opening its composer. */
export type ThreadDraftHandle = {
  draftId: string;
  draftGeneration: number;
  /** Thread the delete targets; a local-only draft may use a local handle. */
  threadId: string;
  inboxId: string;
};

export type ThreadDraftsError = {
  kind: 'thread-unavailable';
  codes: string[];
};

export type LocalThreadDrafts = {
  handles: ThreadDraftHandle[];
  /** Every ID the server may know these copies by. */
  ids: ReadonlySet<string>;
};

/** Scheduled drafts are pending sends; cancel the schedule before discarding. */
function isDiscardableDraft(message: ApiMessage): boolean {
  return message.is_draft && !message.scheduled_send_time;
}

/** Working copies on this device that show under the row; queue only. */
export async function readLocalThreadDrafts(
  rowId: string
): Promise<LocalThreadDrafts> {
  const none = { handles: [], ids: new Set<string>() };
  if (!draftQueueActive()) return none;
  // Storage can be unavailable (signed out, private mode); then there are none.
  const drafts = await ResultAsync.fromPromise(listLocalDrafts(), () => null);
  if (drafts.isErr()) return none;
  const listed = drafts.value.filter(
    (draft) =>
      isDiscardableLocalDraft(draft) && localDraftRowId(draft) === rowId
  );
  return {
    handles: listed.map(
      (draft): ThreadDraftHandle => ({
        draftId: draft.draftId,
        draftGeneration: draft.content.draft_generation ?? 0,
        threadId: draft.serverThreadId ?? draft.threadId ?? rowId,
        inboxId: draft.inboxId ?? '',
      })
    ),
    // The server knows a synced working copy by its server ID.
    ids: new Set(
      listed.flatMap((draft) =>
        draft.serverDraftId
          ? [draft.draftId, draft.serverDraftId]
          : [draft.draftId]
      )
    ),
  };
}

/**
 * Reads the thread's discardable server drafts that the working copies on
 * this device do not already cover. The fetch also warms the thread cache,
 * which the queued deletes of these drafts rebase their optimistic thread
 * onto. A row that exists only on this device has no server thread to read.
 */
export async function readServerThreadDrafts(
  threadId: string,
  local: LocalThreadDrafts
): Promise<Result<ThreadDraftHandle[], ThreadDraftsError>> {
  const result = await fetchAndCacheThread(threadId);
  if (result.isErr()) {
    if (local.handles.length > 0) return ok([]);
    return err({
      kind: 'thread-unavailable',
      codes: result.error.map((error) => error.code),
    });
  }
  const server = result.value.thread.messages
    .filter(
      (message) => isDiscardableDraft(message) && !local.ids.has(message.db_id)
    )
    .map(
      (message): ThreadDraftHandle => ({
        draftId: message.db_id,
        draftGeneration: message.draft_generation,
        threadId,
        inboxId: message.link_id,
      })
    );
  return ok(server);
}
