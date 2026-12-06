import type { SaveEmailDraft } from '@app/features/email-compose/context/compose-capabilities';
import {
  type DraftFormAttachment,
  type ForwardedAttachmentIntent,
  forwardedAttachmentIntentKey,
} from '@app/features/email-compose/core/draft-form-attachments';
import type {
  DraftAttempt,
  LocalDraft,
  LocalDraftAttachment,
} from '@app/features/email-compose/core/local-draft';
import type { EmailMessage } from '@app/features/email-message/core/email-message';
import { analytics } from '@app/lib/analytics';
import { getNativeStagedUpload } from '@core/mobile/nativeStagedUpload';
import { fireAndForget } from '@core/util/fireAndForget';
import { isTauri } from '@core/util/platform';
import type { NormalizedCacheExchangeOptions } from '@graphql-cache/exchange/normalized-cache-exchange';
import type { CacheHost } from '@graphql-cache/host/types';
import type {
  ClaimedMutation,
  MutationInspection,
} from '@graphql-cache/protocol';
import { Telemetry } from '@macro-inc/observability';
import type { OperationResult } from '@urql/core';
import { authKeys } from '../auth/keys';
import type { UserInfoData } from '../auth/user-info';
import { queryClient } from '../client';
import {
  createLocalDraftStore,
  type DraftStorageSession,
  type LocalDraftListOptions,
} from './local-draft-store';

import type { EmailSendIntent } from './send-intent';

export const localDraftStore = createLocalDraftStore(undefined, (event) => {
  const context = {
    storage: 'email-working-copies',
    visibility: document.visibilityState,
    online: navigator.onLine,
  };
  if (event.type === 'failed') {
    analytics.posthog.captureException(event.error, context);
  } else {
    analytics.track('email_draft_storage_' + event.type, context);
  }
});
const fileIds = new WeakMap<File, string>();
const fileCopies = new WeakMap<File, Promise<Blob>>();
const nativeUploadLocks = new Map<string, Promise<void>>();
const pendingWrites = new Set<Promise<LocalDraft>>();
const EPOCH_KEY = 'email-working-copies:epoch';
let documentSession: { accountId: string; epoch: string } | undefined;
let documentSessionOpened = false;
let retiredSession = false;

function storageEpoch() {
  let epoch = localStorage.getItem(EPOCH_KEY);
  if (!epoch) {
    epoch = crypto.randomUUID();
    localStorage.setItem(EPOCH_KEY, epoch);
  }
  return epoch;
}

export async function flushLocalDrafts(): Promise<void> {
  while (pendingWrites.size) await Promise.all([...pendingWrites]);
}

export async function clearLocalDrafts(): Promise<void> {
  // Quarantine before clearing so a failed disk wipe cannot expose old drafts.
  retiredSession = true;
  let quarantineError: unknown;
  let previousEpoch = documentSession?.epoch;
  try {
    previousEpoch ??= localStorage.getItem(EPOCH_KEY) ?? undefined;
    localStorage.setItem(EPOCH_KEY, crypto.randomUUID());
  } catch (error) {
    quarantineError = error;
  }
  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    await Promise.race([
      localDraftStore.clear(true, previousEpoch),
      new Promise<never>((_, reject) => {
        timer = setTimeout(
          () => reject(new Error('Clearing draft storage timed out')),
          2_000
        );
      }),
    ]);
  } catch (error) {
    if (quarantineError)
      throw new AggregateError(
        [quarantineError, error],
        'Unable to clear local drafts'
      );
  } finally {
    clearTimeout(timer);
  }
}

export async function emailStorageSession() {
  const user = queryClient.getQueryData<UserInfoData>(
    authKeys.userInfo.queryKey
  );
  if (!user?.authenticated || !user.id)
    throw new Error('Sign in to save drafts on this device');
  const epoch = storageEpoch();
  if (
    retiredSession ||
    (documentSession &&
      (documentSession.accountId !== user.id ||
        documentSession.epoch !== epoch))
  ) {
    throw new Error(
      'This draft session is no longer active; reload to use the current account'
    );
  }
  documentSession ??= { accountId: user.id, epoch };
  const expected = documentSession;
  let session: DraftStorageSession;
  try {
    session = await localDraftStore.activate(
      expected.accountId,
      expected.epoch,
      () => {
        const current = queryClient.getQueryData<UserInfoData>(
          authKeys.userInfo.queryKey
        );
        return (
          !retiredSession &&
          current?.authenticated === true &&
          current.id === expected.accountId &&
          localStorage.getItem(EPOCH_KEY) === expected.epoch
        );
      },
      // Signing in over another account skips the sign-out that would end
      // its session, so it still owns this epoch. Take over only from a
      // document that has not opened storage (one that has is that account's
      // stale tab) and whose account this document confirmed with the server
      // (a restored identity can still name the previous account).
      () =>
        !documentSessionOpened &&
        (queryClient.getQueryState(authKeys.userInfo.queryKey)?.dataUpdatedAt ??
          0) >= performance.timeOrigin
    );
  } catch (error) {
    // A concurrent call in this document took the storage over meanwhile.
    if (documentSession !== expected) return await emailStorageSession();
    throw error;
  }
  if (session.epoch !== expected.epoch) {
    const current = localStorage.getItem(EPOCH_KEY);
    // A sign-out that ran meanwhile owns the epoch; never write over it.
    if (
      retiredSession ||
      (current !== expected.epoch && current !== session.epoch)
    )
      throw new Error('This draft session is no longer active');
    localStorage.setItem(EPOCH_KEY, session.epoch);
    documentSession = { accountId: session.accountId, epoch: session.epoch };
  }
  documentSessionOpened = true;
  return session;
}

/**
 * Calls `ended` when this document's session can never reopen: another tab
 * moved the epoch off it (a sign-out or another account's takeover), or the
 * signed-in account is no longer the session's. A document signing itself
 * out is excluded.
 */
export function watchEmailStorageEnded(
  accountId: string,
  ended: () => void
): () => void {
  const check = () => {
    if (
      documentSession &&
      !retiredSession &&
      (documentSession.accountId !== accountId ||
        localStorage.getItem(EPOCH_KEY) !== documentSession.epoch)
    )
      ended();
  };
  const onStorage = (event: StorageEvent) => {
    if (event.key === EPOCH_KEY || event.key === null) check();
  };
  // A document restored from the back/forward cache missed storage events.
  const onShow = (event: PageTransitionEvent) => {
    if (event.persisted) check();
  };
  window.addEventListener('storage', onStorage);
  window.addEventListener('pageshow', onShow);
  check();
  return () => {
    window.removeEventListener('storage', onStorage);
    window.removeEventListener('pageshow', onShow);
  };
}

export async function listLocalDrafts(
  options?: LocalDraftListOptions
): Promise<LocalDraft[]> {
  const owner = await emailStorageSession();
  return await localDraftStore.list(owner, options);
}
export async function readLocalDraft(
  id: string
): Promise<LocalDraft | undefined> {
  return await localDraftStore.read(await emailStorageSession(), id);
}

/** Local body HTML uses the same base64 representation as the editor's save input. */
export function localDraftMessage(local: LocalDraft): EmailMessage {
  const content = local.content;
  const time = new Date(local.updatedAt).toISOString();
  return {
    ...content,
    db_id: local.serverDraftId ?? local.draftId,
    thread_db_id: local.serverThreadId ?? local.threadId ?? local.draftId,
    link_id: local.inboxId ?? '',
    is_draft: true,
    is_read: true,
    created_at: time,
    updated_at: time,
    body_html_sanitized: content.body_html,
    to: content.to ?? [],
    cc: content.cc ?? [],
    bcc: content.bcc ?? [],
    from: { email: local.senderEmail ?? '' },
    labels: [],
    attachments: local.attachments.flatMap((attachment) =>
      attachment.type === 'native'
        ? [
            {
              db_id: attachment.attachmentId,
              filename: attachment.fileName,
              mime_type: attachment.mimeType,
              size_bytes: attachment.fileSize,
              reference_url: attachment.referenceUrl,
            },
          ]
        : []
    ),
    attachments_draft: local.attachments.flatMap((attachment) =>
      attachment.type === 'remote'
        ? [
            {
              id: attachment.attachmentId,
              file_name: attachment.fileName,
              content_type: attachment.contentType,
              size: attachment.fileSize,
              s3_key: '',
            },
          ]
        : []
    ),
    attachments_forwarded: local.attachments.flatMap((attachment) =>
      attachment.type === 'forwarded'
        ? [
            {
              attachment_id: attachment.attachmentId,
              filename: attachment.fileName,
              mime_type: attachment.mimeType,
              size_bytes: attachment.fileSize,
            },
          ]
        : []
    ),
  };
}

async function copyFile(file: File): Promise<Blob> {
  let pending = fileCopies.get(file);
  if (!pending) {
    pending = (async () => {
      const staged = getNativeStagedUpload(file);
      if (!staged) return file;
      if (!staged.previewSrc) {
        // Desktop tags the real pasted File, which still holds its bytes.
        if (file.size === staged.size) return file;
        throw new Error('Attachment bytes are unavailable on this device');
      }
      const response = await fetch(staged.previewSrc);
      if (!response.ok)
        throw new Error('Unable to preserve attachment on this device');
      const blob = await response.blob();
      if (blob.size !== staged.size)
        throw new Error('Attachment size mismatch');
      return blob;
    })();
    fileCopies.set(file, pending);
  }
  try {
    return await pending;
  } catch (error) {
    fileCopies.delete(file);
    throw error;
  }
}

export type LocalDraftInput = SaveEmailDraft & {
  expectedRevision?: number;
  expectedGeneration?: string;
  attachments: readonly DraftFormAttachment[];
  senderEmail?: string;
};

/** Called on every edit, including edits made while server autosave is paused. */
export function saveLocalDraft(input: LocalDraftInput): Promise<LocalDraft> {
  const write = persistLocalDraft(input);
  pendingWrites.add(write);
  fireAndForget(finishLocalWrite(write), 'email-local-drafts');
  return write;
}

async function finishLocalWrite(write: Promise<LocalDraft>): Promise<void> {
  try {
    await write;
  } catch {
    /* The caller reports the original write failure. */
  } finally {
    pendingWrites.delete(write);
  }
}

async function persistLocalDraft(input: LocalDraftInput): Promise<LocalDraft> {
  const owner = await emailStorageSession();
  const id = input.clientHandles?.draftId ?? input.draft.db_id;
  if (!id)
    throw new Error('Draft identity must be minted before local persistence');
  const previous = await localDraftStore.read(owner, id);
  const key = previous?.key ?? id;
  const files = new Map<string, Blob>();
  const attachments: LocalDraftAttachment[] = [];
  for (const attachment of input.attachments) {
    // Document attachments exist only in the AI draft composer, which keeps no
    // local draft.
    if (attachment.type === 'document') continue;
    if (attachment.type === 'forwarded') {
      const { registrationUnverified: _unverified, ...stored } = attachment;
      attachments.push(stored);
      continue;
    }
    if (attachment.type !== 'local') {
      attachments.push({ ...attachment });
      continue;
    }
    let fileId = fileIds.get(attachment.file);
    if (!fileId) {
      fileId = crypto.randomUUID();
      fileIds.set(attachment.file, fileId);
    }
    const blob = await copyFile(attachment.file);
    files.set(fileId, blob);
    const old = previous?.attachments.find(
      (entry) => entry.type === 'local' && entry.id === fileId
    );
    attachments.push({
      type: 'local',
      id: fileId,
      name: attachment.file.name,
      mimeType: blob.type || attachment.file.type,
      size: blob.size,
      lastModified: attachment.file.lastModified,
      attachmentId: attachment.attachmentId,
      uploaded:
        !!attachment.attachmentId &&
        (attachment.uploaded === true ||
          (old?.type === 'local' &&
            old.attachmentId === attachment.attachmentId &&
            old.uploaded)),
    });
  }
  return await localDraftStore.save(
    owner,
    {
      key,
      expectedRevision: input.expectedRevision ?? previous?.revision ?? 0,
      accountId: owner.accountId,
      generation:
        input.expectedGeneration ??
        previous?.generation ??
        (await localDraftStore.generation(owner, key)),
      draftId: previous?.draftId ?? id,
      threadId:
        previous?.threadId ??
        input.clientHandles?.threadId ??
        input.draft.thread_db_id ??
        undefined,
      serverDraftId:
        previous?.serverDraftId ??
        (input.clientHandles ? undefined : (input.draft.db_id ?? undefined)),
      serverThreadId: previous?.serverThreadId,
      inboxId: input.inboxId,
      senderEmail: input.draft.sender_email ?? input.senderEmail,
      content: structuredClone({
        ...input.draft,
        replying_to_id:
          input.draft.replying_to_id ?? previous?.content.replying_to_id,
        provider_id: input.draft.provider_id ?? previous?.content.provider_id,
        provider_thread_id:
          input.draft.provider_thread_id ??
          previous?.content.provider_thread_id,
        thread_db_id:
          input.draft.thread_db_id ?? previous?.content.thread_db_id,
      }),
      attachments,
      status: 'dirty',
    },
    files
  );
}

export async function restoreLocalAttachments(
  local: LocalDraft,
  registeredForwarded?: ReadonlySet<string>
): Promise<DraftFormAttachment[]> {
  const owner = await emailStorageSession();
  const attachments: DraftFormAttachment[] = [];
  const removed = new Set(
    local.removedForwardedAttachments?.map(forwardedAttachmentIntentKey)
  );
  for (const attachment of local.attachments) {
    if (attachment.type !== 'local') {
      const cancelled =
        attachment.type === 'forwarded' &&
        removed.has(forwardedAttachmentIntentKey(attachment));
      if (
        attachment.type === 'forwarded' &&
        attachment.registrationPending !== false &&
        cancelled &&
        !registeredForwarded?.has(attachment.attachmentId)
      )
        continue;
      attachments.push(
        attachment.type === 'forwarded'
          ? {
              ...attachment,
              registrationPending:
                !cancelled &&
                !registeredForwarded?.has(attachment.attachmentId) &&
                (!local.serverDraftId ||
                  attachment.registrationPending !== false),
              ...(local.serverDraftId &&
              (cancelled ||
                (attachment.registrationPending === false &&
                  !registeredForwarded?.has(attachment.attachmentId)))
                ? { registrationUnverified: true }
                : {}),
            }
          : attachment
      );
      continue;
    }
    const blob = await localDraftStore.file(owner, local.key, attachment.id);
    if (!blob)
      throw new Error(
        `The locally saved attachment ${attachment.name} is unavailable`
      );
    const file = new File([blob], attachment.name, {
      type: attachment.mimeType,
      lastModified: attachment.lastModified,
    });
    fileIds.set(file, attachment.id);
    attachments.push({
      type: 'local',
      file,
      attachmentId: attachment.attachmentId,
      uploaded: attachment.uploaded,
      uploadPending: !attachment.uploaded && !!attachment.attachmentId,
    });
  }
  return attachments;
}

export function draftSyncPaused(local: LocalDraft): boolean {
  return (
    local.status === 'failed' ||
    local.status === 'unconfirmed' ||
    local.status === 'delete-failed'
  );
}

export async function resumeLocalDraft(
  id: string,
  retireGeneration?: string
): Promise<void> {
  const owner = await emailStorageSession();
  const draft = await localDraftStore.read(owner, id);
  if (!draft) return;
  await localDraftStore.update(owner, draft.key, (current) => ({
    ...current,
    // Explicit send recovery keeps newer edits and their blobs while fencing
    // callbacks from the send's old lifetime. Concurrent restores rotate once.
    generation:
      current.generation === retireGeneration
        ? crypto.randomUUID()
        : current.generation,
    status: 'dirty',
    errorCode: undefined,
    latestAttemptId: undefined,
    queuedAttemptId: undefined,
    deleteAttemptId: undefined,
  }));
}

export async function forgetLocalDraft(
  id: string,
  expected?: Pick<LocalDraft, 'generation' | 'revision'>
): Promise<void> {
  const owner = await emailStorageSession();
  const draft = await localDraftStore.read(owner, id);
  if (draft)
    await localDraftStore.update(owner, draft.key, (current) =>
      expected &&
      (current.generation !== expected.generation ||
        current.revision !== expected.revision)
        ? current
        : undefined
    );
}

/** Only an explicit server Undo may start a fresh lifetime for a retired handle. */
export async function reviveLocalDraft(id: string): Promise<void> {
  const owner = await emailStorageSession();
  await localDraftStore.generation(owner, id, true);
}

export async function clearLocalAttachmentReceipt(
  draftId: string,
  attachmentId: string
): Promise<void> {
  const owner = await emailStorageSession();
  const draft = await localDraftStore.read(owner, draftId);
  if (!draft) return;
  await localDraftStore.update(owner, draft.key, (current) => ({
    ...current,
    attachments: current.attachments.map((attachment) =>
      attachment.type === 'local' && attachment.attachmentId === attachmentId
        ? { ...attachment, attachmentId: undefined, uploaded: false }
        : attachment
    ),
  }));
}

export async function recordForwardedAttachmentRegistration(
  draftId: string,
  draftGeneration: number,
  attachmentId: string,
  registrationIntent?: string
): Promise<void> {
  const owner = await emailStorageSession();
  const draft = await localDraftStore.read(owner, draftId);
  if (!draft) return;
  await localDraftStore.update(owner, draft.key, (current) => {
    if (
      current.generation !== draft.generation ||
      current.serverDraftId !== draftId ||
      (current.content.draft_generation ?? 0) !== draftGeneration
    )
      return current;
    return {
      ...current,
      attachments: current.attachments.map((attachment) =>
        attachment.type === 'forwarded' &&
        attachment.attachmentId === attachmentId &&
        attachment.registrationIntent === registrationIntent
          ? { ...attachment, registrationPending: false }
          : attachment
      ),
    };
  });
}

export async function readRemovedForwardedAttachments(
  draftId: string,
  draftGeneration: number
): Promise<ReadonlySet<string>> {
  const draft = await readLocalDraft(draftId);
  return new Set(
    draft?.serverDraftId === draftId &&
      (draft.content.draft_generation ?? 0) === draftGeneration
      ? draft.removedForwardedAttachments?.map(forwardedAttachmentIntentKey)
      : undefined
  );
}

export async function recordForwardedAttachmentRemoval(
  draftId: string,
  draftGeneration: number,
  removed: ForwardedAttachmentIntent
): Promise<void> {
  const owner = await emailStorageSession();
  const draft = await localDraftStore.read(owner, draftId);
  if (!draft) return;
  await localDraftStore.update(owner, draft.key, (current) => {
    if (
      current.generation !== draft.generation ||
      current.serverDraftId !== draftId ||
      (current.content.draft_generation ?? 0) !== draftGeneration
    )
      return current;
    const cancelled = new Map(
      current.removedForwardedAttachments?.map((file) => [
        forwardedAttachmentIntentKey(file),
        file,
      ])
    );
    cancelled.set(forwardedAttachmentIntentKey(removed), removed);
    if (!removed.registrationIntent) {
      const file = current.attachments.find(
        (file) =>
          file.type === 'forwarded' &&
          file.attachmentId === removed.attachmentId
      );
      if (file?.type === 'forwarded' && file.registrationIntent)
        cancelled.set(file.registrationIntent, {
          attachmentId: file.attachmentId,
          registrationIntent: file.registrationIntent,
        });
    }
    return {
      ...current,
      removedForwardedAttachments: [...cancelled.values()],
    };
  });
}

/** Retire receipts that disagree with a fresh read of the same draft. */
export async function clearRemovedForwardedReceipts(
  local: LocalDraft,
  removedIds: ReadonlySet<string>
): Promise<void> {
  const owner = await emailStorageSession();
  await localDraftStore.update(owner, local.key, (current) =>
    current.generation === local.generation &&
    current.revision === local.revision
      ? {
          ...current,
          attachments: current.attachments.filter(
            (file) =>
              file.type !== 'forwarded' ||
              file.registrationPending !== false ||
              !removedIds.has(file.attachmentId)
          ),
        }
      : current
  );
}

/** A record ID is not an upload receipt; persist both stages independently. */
export async function recordLocalAttachment(
  draftId: string,
  file: File,
  attachmentId: string | undefined,
  uploaded: boolean,
  expectedGeneration?: string
): Promise<void> {
  const owner = await emailStorageSession();
  const draft = await localDraftStore.read(owner, draftId);
  const id = fileIds.get(file);
  if (
    !draft ||
    !id ||
    (expectedGeneration && draft.generation !== expectedGeneration)
  )
    return;
  await localDraftStore.update(owner, draft.key, (current) => {
    if (current.generation !== draft.generation) return current;
    const attachments = current.attachments.map((attachment) =>
      attachment.type === 'local' && attachment.id === id
        ? { ...attachment, attachmentId, uploaded }
        : attachment
    );
    return {
      ...current,
      attachments,
      status:
        !draftSyncPaused(current) &&
        current.status !== 'deleting' &&
        current.acknowledgedRevision === current.revision &&
        !attachments.some(
          (attachment) => attachment.type === 'local' && !attachment.uploaded
        )
          ? 'synced'
          : current.status,
    };
  });
}

/**
 * Whether the copy is being discarded: requested beside it, or admitted by the
 * queue. Only an edit withdraws a request, so until one does no save of this
 * copy may take the discard's place in the queue.
 */
function draftDiscardPending(local: LocalDraft): boolean {
  return local.status === 'deleting' || local.deleteAttemptId !== undefined;
}

export async function beginDraftAttempt(
  local: LocalDraft,
  operation: 'delete'
): Promise<DraftAttempt>;
/**
 * Resolves with nothing unless the copy still carries the request `resumes`
 * on the revision read: an edit withdrew it, or a tab queued it.
 */
export async function beginDraftAttempt(
  local: LocalDraft,
  operation: 'delete',
  resumes: string
): Promise<DraftAttempt | undefined>;
/** Resolves with nothing when the copy is being discarded: the save must not be queued. */
export async function beginDraftAttempt(
  local: LocalDraft,
  operation: 'save'
): Promise<DraftAttempt | undefined>;
export async function beginDraftAttempt(
  local: LocalDraft,
  operation: 'save' | 'delete',
  resumes?: string
): Promise<DraftAttempt | undefined> {
  const owner = await emailStorageSession();
  if (local.accountId !== owner.accountId)
    throw new Error('This draft belongs to a previous account');
  let id: string = crypto.randomUUID();
  let discarding = false;
  // A copy gone before the update leaves nothing to resume.
  let superseded = resumes !== undefined;
  await localDraftStore.update(owner, local.key, (current) => {
    discarding = operation === 'save' && draftDiscardPending(current);
    superseded =
      resumes !== undefined &&
      (current.generation !== local.generation ||
        current.revision !== local.revision ||
        current.status === 'deleting' ||
        current.deleteAttemptId !== resumes);
    if (
      superseded ||
      current.generation !== local.generation ||
      current.revision !== local.revision
    )
      return current;

    // A discard waits beside the copy: the queue is a second store, so the
    // copy only becomes `deleting` once the queue admits the delete. One
    // already requested or admitted keeps its attempt, so the next tab's
    // replay and the tab that asked queue the same delete: a new attempt
    // would replace the admitted one in the queue, which then refuses it.
    if (operation === 'delete') {
      if (current.status === 'deleting') {
        id = current.latestAttemptId ?? id;
        return current;
      }
      id = current.deleteAttemptId ?? id;
      return { ...current, deleteAttemptId: id };
    }

    // A save of the revision being discarded is older than the discard,
    // whichever started first: a newer edit would have withdrawn the request.
    if (draftSyncPaused(current) || discarding) return current;

    return {
      ...current,
      latestAttemptId: id,
      queuedAttemptId: undefined,
      status: 'dirty',
    };
  });
  if (discarding || superseded) return undefined;
  return {
    kind: 'email-draft',
    id,
    draftKey: local.key,
    accountId: owner.accountId,
    generation: local.generation,
    revision: local.revision,
    operation,
  };
}

/**
 * A delete that never reached the queue leaves the working copy with its
 * editor. Dropping the request also refuses a replay of an enqueue whose
 * outcome was uncertain.
 */
export async function abandonDraftDelete(attempt: DraftAttempt): Promise<void> {
  const owner = await emailStorageSession();
  if (owner.accountId !== attempt.accountId) return;
  await localDraftStore.update(owner, attempt.draftKey, (draft) =>
    draft.generation === attempt.generation &&
    draft.deleteAttemptId === attempt.id
      ? { ...draft, deleteAttemptId: undefined }
      : draft
  );
}

/**
 * Admission is separate from intent: two stores cannot enqueue atomically.
 * Returns the copy as admission left it.
 */
export async function markDraftAttemptQueued(
  attempt: DraftAttempt
): Promise<LocalDraft | undefined> {
  const owner = await emailStorageSession();
  if (owner.accountId !== attempt.accountId) return;
  return await localDraftStore.update(owner, attempt.draftKey, (draft) => {
    if (draft.generation !== attempt.generation) return draft;

    if (attempt.operation === 'delete') {
      // Already admitted, by an earlier claim or by a build that marked the
      // copy when the discard began.
      if (draft.status === 'deleting')
        return draft.latestAttemptId === attempt.id
          ? { ...draft, queuedAttemptId: attempt.id }
          : draft;

      // The discard applies only to the revision the user discarded.
      if (
        draft.deleteAttemptId !== attempt.id ||
        draft.revision !== attempt.revision
      )
        return draft;

      return {
        ...draft,
        deleteAttemptId: undefined,
        latestAttemptId: attempt.id,
        queuedAttemptId: attempt.id,
        status: 'deleting',
      };
    }

    if (
      draft.latestAttemptId !== attempt.id ||
      draftSyncPaused(draft) ||
      draft.status === 'synced'
    )
      return draft;

    return {
      ...draft,
      queuedAttemptId: attempt.id,
      status: draft.revision === attempt.revision ? 'queued' : draft.status,
    };
  });
}

function attemptOf(
  mutation: Pick<ClaimedMutation, 'clientMetadata'>
): DraftAttempt | undefined {
  const value = mutation.clientMetadata;
  if (
    !value ||
    value.kind !== 'email-draft' ||
    typeof value.id !== 'string' ||
    typeof value.draftKey !== 'string' ||
    typeof value.accountId !== 'string' ||
    typeof value.generation !== 'string' ||
    typeof value.revision !== 'number' ||
    (value.operation !== 'save' && value.operation !== 'delete')
  )
    return;
  return value as DraftAttempt;
}

function object(value: unknown): Record<string, unknown> {
  return value && typeof value === 'object'
    ? (value as Record<string, unknown>)
    : {};
}
function objects(value: unknown): Record<string, unknown>[] {
  return Array.isArray(value) ? value.map(object) : [];
}
function text(value: unknown): string | undefined {
  return typeof value === 'string' ? value : undefined;
}

/**
 * Whether a send on this device has taken the draft. Its content travels
 * with the send, so a queued save of it, and that save's outcome, no longer
 * speak for the working copy.
 */
export async function emailSendOwnsDraft(
  draftId: string,
  attempt?: DraftAttempt
): Promise<boolean> {
  const intents = await readLocalEmailSends();
  return intents.some((value) => {
    const intent = object(value);
    const metadata = object(intent.metadata);
    if (metadata.kind !== 'email-send-v1') return false;
    const payload = object(metadata.payload);
    const response = object(intent.response);
    const sent = object(
      object(response.cancelEmailSend ?? response.sendEmailMessage).attempt
    );
    if (
      (intent.locallyCancelled || sent.status === 'CANCELLED') &&
      attempt &&
      attempt.generation !== object(payload.workingCopy).generation
    )
      return false;
    return [
      object(payload.draft).draftId,
      object(payload.workingCopy).key,
      object(sent.message).id,
    ].includes(draftId);
  });
}

/**
 * Replay bookkeeping runs even when no composer is mounted. `finishDiscard`
 * queues the delete of a copy whose discard was requested but never queued.
 */
export function localDraftQueueLifecycle(
  host: CacheHost,
  finishDiscard: (draft: LocalDraft) => Promise<void>
): Pick<
  NormalizedCacheExchangeOptions,
  'prepareMutationQueue' | 'beforeMutationAttempt' | 'onMutationAttemptResult'
> {
  let initialized: Promise<void> | undefined;
  const legacy = new Map<string, DraftAttempt>();
  const migrated = new Map<string, number>();
  const previousAccount = new Set<string>();
  async function ownedBySend(mutation: ClaimedMutation | MutationInspection) {
    if (
      mutation.operationName !== 'SaveEmailDraft' &&
      mutation.operationName !== 'DeleteEmailDraft'
    )
      return false;
    const id = text(object(mutation.variables.input).draftId);
    if (!id) return false;
    return await emailSendOwnsDraft(id, attemptOf(mutation));
  }
  async function preserveLegacy(
    mutation: MutationInspection
  ): Promise<DraftAttempt | undefined> {
    if (
      mutation.operationName !== 'SaveEmailDraft' &&
      mutation.operationName !== 'DeleteEmailDraft'
    )
      return;
    if (await ownedBySend(mutation)) return;
    const known = legacy.get(mutation.transactionId);
    if (known) return known;
    const owner = await emailStorageSession();
    // Queued before this account took the storage over: the previous account
    // never signed out, and its sign-out would have discarded this intent.
    if (owner.replaced && !((mutation.enqueuedAtMs ?? 0) > owner.replaced.at)) {
      previousAccount.add(mutation.transactionId);
      return;
    }
    const storageGeneration = await host.currentStorageGeneration();
    const saved = (await localDraftStore.attempts(owner)).find(
      (entry) =>
        entry.transactionId === mutation.transactionId &&
        entry.storageGeneration === storageGeneration
    );
    if (saved) {
      const previous = await localDraftStore.read(owner, saved.draftKey);
      const previousId = text(object(mutation.variables.input).draftId);
      if (previous && previousId && previous.revision === saved.revision)
        migrated.set(previousId, previous.revision);
      legacy.set(mutation.transactionId, saved);
      return saved;
    }
    const input = object(mutation.variables.input);
    const id = text(input.draftId);
    if (!id) throw new Error('Queued email draft has no recoverable identity');
    let draft = await localDraftStore.read(owner, id);
    let revision = 0;
    if (
      mutation.operationName === 'SaveEmailDraft' &&
      (!draft || migrated.get(id) === draft.revision)
    ) {
      const optimistic = object(object(mutation.optimisticData).saveEmailDraft);
      // Permission retirement preserves authored attachment/sender recovery
      // metadata while removing the copied response that contained it.
      const message = object(
        optimistic.draft ?? object(mutation.clientMetadata).legacyDraftRecovery
      );
      const attachments: LocalDraftAttachment[] = [
        ...objects(message.attachmentsDraft).map(
          (attachment): LocalDraftAttachment => ({
            type: 'remote',
            attachmentId: String(attachment.id),
            fileName: String(attachment.fileName ?? ''),
            contentType: String(attachment.contentType ?? ''),
            fileSize: Number(attachment.size ?? 0),
            url: String(attachment.s3Key ?? ''),
          })
        ),
        ...objects(message.attachmentsForwarded).map(
          (attachment): LocalDraftAttachment => ({
            type: 'forwarded',
            attachmentId: String(attachment.attachmentId),
            fileName: String(attachment.filename ?? ''),
            mimeType: String(attachment.mimeType ?? ''),
            fileSize: Number(attachment.sizeBytes ?? 0),
          })
        ),
      ];
      const contacts = (value: unknown) =>
        objects(value).map((entry) => ({
          email: String(entry.email ?? ''),
          name: text(entry.name),
          photo_url: text(entry.photoUrl),
        }));
      draft = await localDraftStore.save(owner, {
        expectedRevision: draft?.revision ?? 0,
        key: draft?.key ?? id,
        accountId: owner.accountId,
        generation: draft?.generation ?? crypto.randomUUID(),
        draftId: draft?.draftId ?? id,
        threadId: text(input.threadDbId),
        inboxId: text(input.linkId) ?? text(message.linkId),
        senderEmail: text(object(message.from).email),
        content: {
          subject: String(input.subject ?? ''),
          sender_email:
            text(input.senderEmail) ?? text(object(message.from).email),
          body_html: text(input.bodyHtml),
          body_text: text(input.bodyText),
          body_macro: text(input.bodyMacro),
          replying_to_id: text(input.replyingToId),
          provider_id: text(input.providerId),
          provider_thread_id: text(input.providerThreadId),
          to: contacts(input.to),
          cc: contacts(input.cc),
          bcc: contacts(input.bcc),
        },
        attachments,
        status: 'queued',
      });
      migrated.set(id, draft.revision);
      revision = draft.revision;
    }
    if (!draft) return;
    const attempt: DraftAttempt = {
      kind: 'email-draft',
      id: crypto.randomUUID(),
      draftKey: draft.key,
      accountId: owner.accountId,
      generation: draft.generation,
      revision,
      operation:
        mutation.operationName === 'DeleteEmailDraft' ? 'delete' : 'save',
    };
    // The mapping is only for queue records written by an older app version.
    await localDraftStore.recordAttempt(owner, {
      ...attempt,
      transactionId: mutation.transactionId,
      storageGeneration,
    });
    if (revision || !draft.latestAttemptId)
      await localDraftStore.update(owner, draft.key, (current) =>
        current.revision !== draft.revision
          ? current
          : {
              ...current,
              latestAttemptId: attempt.id,
              queuedAttemptId: attempt.id,
              status: attempt.operation === 'delete' ? 'deleting' : 'queued',
            }
      );
    legacy.set(mutation.transactionId, attempt);
    return attempt;
  }
  async function prepare() {
    const owner = await emailStorageSession();
    if (!host.inspectMutations)
      throw new Error('Draft recovery requires an updated cache runtime');
    const before = await localDraftStore.list(owner);
    const queue = await host.inspectMutations();
    const storageGeneration = await host.currentStorageGeneration();
    for (const mutation of queue)
      if (!attemptOf(mutation)) await preserveLegacy(mutation);
    const active = new Set(
      queue.map(
        (mutation) =>
          (attemptOf(mutation) ?? legacy.get(mutation.transactionId))?.draftKey
      )
    );
    const queuedDeletes = new Set(
      queue
        .filter((mutation) => mutation.operationName === 'DeleteEmailDraft')
        .map(
          (mutation) =>
            (attemptOf(mutation) ?? legacy.get(mutation.transactionId))
              ?.draftKey
        )
    );
    const discards: LocalDraft[] = [];
    for (const draft of before) {
      // The tab that asked closed before the queue admitted the delete; a
      // save still queued is the one it replaces. A tab still discarding the
      // draft queues the same attempt, which coalesces.
      if (draft.deleteAttemptId !== undefined && draft.status !== 'deleting') {
        if (
          !queuedDeletes.has(draft.key) &&
          !(await emailSendOwnsDraft(draft.key))
        )
          discards.push(draft);
        continue;
      }
      if (active.has(draft.key)) continue;

      const unchanged = (current: LocalDraft) =>
        current.generation === draft.generation &&
        current.revision === draft.revision &&
        current.latestAttemptId === draft.latestAttemptId &&
        current.status === draft.status;
      const admitted =
        !!draft.queuedAttemptId &&
        draft.queuedAttemptId === draft.latestAttemptId;

      // An older build marked the copy when a discard began. One that never
      // reached the queue returns to its editor, as an abandoned delete does.
      if (draft.status === 'deleting' && !admitted) {
        await localDraftStore.update(owner, draft.key, (current) =>
          unchanged(current)
            ? { ...current, latestAttemptId: undefined, status: 'dirty' }
            : current
        );
        continue;
      }

      // Dirty copies can belong to another tab's live debounce. Only reconcile
      // an unchanged intent that was actually marked as enqueued/deleting.
      if (
        !admitted ||
        (draft.status !== 'queued' && draft.status !== 'deleting')
      )
        continue;
      // A save that lost to its draft's send has left the queue; the send
      // settles the copy.
      if (await emailSendOwnsDraft(draft.key)) continue;
      const status =
        draft.status === 'deleting' ? 'delete-failed' : 'unconfirmed';
      const marked = await localDraftStore.update(
        owner,
        draft.key,
        (current) => (unchanged(current) ? { ...current, status } : current)
      );
      if (marked?.status === status)
        reportDraftSyncFailure(draft.key, status, 'queue-entry-missing');
    }
    const transactions = new Set(
      queue.map((mutation) => mutation.transactionId)
    );
    for (const attempt of await localDraftStore.attempts(owner)) {
      if (
        attempt.storageGeneration !== storageGeneration ||
        !transactions.has(attempt.transactionId)
      )
        await localDraftStore.removeAttempt(
          owner,
          attempt.storageGeneration,
          attempt.transactionId
        );
    }
    // Never awaited: the queue waits for this recovery before claiming the
    // delete it enqueues.
    for (const draft of discards)
      fireAndForget(finishDiscard(draft), 'email-draft-discard');
  }
  async function resolveAttempt(mutation: ClaimedMutation) {
    const current = attemptOf(mutation) ?? legacy.get(mutation.transactionId);
    if (
      current ||
      (mutation.operationName !== 'SaveEmailDraft' &&
        mutation.operationName !== 'DeleteEmailDraft')
    )
      return current;
    if (!host.inspectMutations)
      throw new Error('Cannot preserve queued email draft');
    const queued = (await host.inspectMutations()).find(
      (entry) => entry.transactionId === mutation.transactionId
    );
    if (!queued)
      throw new Error('Queued email draft disappeared before recovery');
    return await preserveLegacy(queued);
  }
  const accountKnown = () => {
    const user = queryClient.getQueryData<UserInfoData>(
      authKeys.userInfo.queryKey
    );
    return !!user?.authenticated && !!user.id;
  };
  return {
    async prepareMutationQueue() {
      // Signed-out tabs have no drafts, and a signed-in tab's first drain
      // can run before user info loads. Retry later instead of failing.
      if (!accountKnown()) return false;
      try {
        initialized ??= prepare();
        await initialized;
      } catch (error) {
        initialized = undefined;
        throw error;
      }
    },
    async beforeMutationAttempt(mutation) {
      // Without the account, a draft cannot be checked against its working
      // copy; rejecting it here would roll back the saved intent.
      if (
        !accountKnown() &&
        (attemptOf(mutation) ||
          legacy.has(mutation.transactionId) ||
          mutation.operationName === 'SaveEmailDraft' ||
          mutation.operationName === 'DeleteEmailDraft')
      )
        return 'defer';
      if (await ownedBySend(mutation)) return false;
      const attempt = await resolveAttempt(mutation);
      if (!attempt) return !previousAccount.has(mutation.transactionId);
      const owner = await emailStorageSession();
      if (owner.accountId !== attempt.accountId) return false;
      const local = await localDraftStore.read(owner, attempt.draftKey);
      if (!local || local.generation !== attempt.generation) return false;
      const marked = await markDraftAttemptQueued(attempt);
      if (attempt.operation === 'delete')
        return (
          marked?.status === 'deleting' && marked.latestAttemptId === attempt.id
        );

      return (
        !draftSyncPaused(local) &&
        local.status !== 'deleting' &&
        attempt.revision >= local.acknowledgedRevision
      );
    },
    async onMutationAttemptResult(mutation, result, retry) {
      if (
        result.error?.graphQLErrors.some(
          (error) => error.extensions.code === 'LOCAL_RECOVERY_FAILED'
        )
      )
        initialized = undefined;
      const attempt = attemptOf(mutation) ?? legacy.get(mutation.transactionId);
      if (!attempt || retry) return;
      // A save already on the wire when its draft was sent loses to that
      // send; the server's refusal is not the working copy's failure.
      const failed = !!result.error || result.data == null;
      if (failed && (await ownedBySend(mutation))) return;
      await settleDraftAttempt(attempt, result, mutation.superseded);
    },
  };
}

async function settleDraftAttempt(
  attempt: DraftAttempt,
  result: OperationResult,
  superseded: boolean
) {
  const owner = await emailStorageSession();
  if (owner.accountId !== attempt.accountId) return;
  const code = result.error?.graphQLErrors[0]?.extensions.code;
  const errorCode = typeof code === 'string' ? code : 'INTERNAL';
  const failed = !!result.error || result.data == null;
  const payload = result.data?.saveEmailDraft;
  const outcome: { rejected?: 'failed' | 'delete-failed' } = {};
  await localDraftStore.update(owner, attempt.draftKey, (draft) => {
    outcome.rejected = undefined;
    if (draft.generation !== attempt.generation) return draft;
    if (code === 'DRAFT_ALREADY_SENT') return undefined;
    const latest = draft.latestAttemptId === attempt.id;
    if (attempt.operation === 'delete') {
      // A discard the queue never admitted is still this copy's open request.
      // Its composer has left, so a failure must stay with the copy.
      const requested = draft.deleteAttemptId === attempt.id;
      if (!latest && !requested) return draft;
      if (!failed) return undefined;
      outcome.rejected = 'delete-failed';
      return {
        ...draft,
        deleteAttemptId: undefined,
        status: 'delete-failed',
        errorCode,
      };
    }
    if (failed) {
      if (superseded || !latest) return draft;
      outcome.rejected = 'failed';
      return { ...draft, status: 'failed', errorCode };
    }
    const acknowledgedRevision = Math.max(
      draft.acknowledgedRevision,
      attempt.revision
    );
    return {
      ...draft,
      acknowledgedRevision,
      serverDraftId: payload?.draftId ?? draft.serverDraftId,
      serverThreadId: payload?.thread?.id ?? draft.serverThreadId,
      status:
        latest && !draftSyncPaused(draft) && draft.status !== 'deleting'
          ? draft.revision !== attempt.revision ||
            draft.attachments.some(
              (attachment) =>
                attachment.type === 'local' && !attachment.uploaded
            )
            ? 'dirty'
            : 'synced'
          : draft.status,
    };
  });
  if (outcome.rejected)
    reportDraftSyncFailure(
      attempt.draftKey,
      outcome.rejected,
      'attempt-rejected',
      errorCode
    );
}

/**
 * A working copy that now needs the user to retry. Identity and codes only,
 * never content.
 */
function reportDraftSyncFailure(
  draftKey: string,
  status: 'failed' | 'unconfirmed' | 'delete-failed',
  cause: 'attempt-rejected' | 'queue-entry-missing',
  errorCode?: string
) {
  Telemetry.warn('email_draft.sync_failed', {
    'email_draft.draft_id': draftKey,
    'email_draft.status': status,
    'email_draft.cause': cause,
    'email_draft.error_code': errorCode,
  });
}

export async function readLocalEmailSends(): Promise<EmailSendIntent[]> {
  return await localDraftStore.sends(await emailStorageSession());
}
export async function persistLocalEmailSend(
  intent: EmailSendIntent,
  reserve = false
): Promise<EmailSendIntent> {
  return await localDraftStore.putSend(
    await emailStorageSession(),
    intent,
    reserve
  );
}
export async function removeLocalEmailSend(uuid: string): Promise<void> {
  await localDraftStore.removeSend(await emailStorageSession(), uuid);
}
export async function readRemovedEmailSendCopy(
  draftId: string
): Promise<Pick<LocalDraft, 'generation' | 'revision'> | undefined> {
  return await localDraftStore.sentCopy(await emailStorageSession(), draftId);
}
export function watchLocalEmailSends(changed: () => void): () => void {
  return localDraftStore.subscribe(changed);
}

/** Web Locks serialize one durable file's upload across composers and tabs. */
export async function withLocalAttachmentUpload(
  draftId: string,
  file: File,
  upload: (
    receipt: Extract<LocalDraftAttachment, { type: 'local' }>,
    generation: string
  ) => Promise<void>
): Promise<void> {
  const owner = await emailStorageSession();
  const draft = await localDraftStore.read(owner, draftId);
  const id = fileIds.get(file);
  if (!draft || !id)
    throw new Error('Save the attachment on this device before uploading');
  const name = `macro-email-upload:${owner.accountId}:${draft.key}:${draft.generation}:${id}`;
  const run = async () => {
    await emailStorageSession();
    const current = await localDraftStore.read(owner, draft.key);
    const receipt = current?.attachments.find(
      (attachment) => attachment.type === 'local' && attachment.id === id
    );
    if (current?.generation !== draft.generation || receipt?.type !== 'local')
      throw new Error('This attachment belongs to an obsolete draft');
    await upload(receipt, current.generation);
  };
  if (navigator.locks) {
    await navigator.locks.request(name, run);
    return;
  }
  if (!isTauri())
    throw new Error('This browser cannot safely upload queued attachments');
  // The native app has one main webview; serialize its composers even on older WebKit.
  const previous = nativeUploadLocks.get(name) ?? Promise.resolve();
  const next = previous.catch(() => {}).then(run);
  nativeUploadLocks.set(name, next);
  try {
    await next;
  } finally {
    if (nativeUploadLocks.get(name) === next) nativeUploadLocks.delete(name);
  }
}
