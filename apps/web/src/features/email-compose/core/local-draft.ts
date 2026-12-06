import type { ForwardedAttachmentIntent } from './draft-form-attachments';
import type { EmailDraft } from './email-draft';

/** A recoverable working copy, independent of any network mutation. */
export type LocalDraftStatus =
  | 'dirty'
  | 'queued'
  | 'synced'
  | 'failed'
  | 'unconfirmed'
  | 'deleting'
  | 'delete-failed';

export type LocalDraftAttachment =
  | {
      type: 'local';
      id: string;
      name: string;
      mimeType: string;
      size: number;
      lastModified: number;
      attachmentId?: string;
      uploaded: boolean;
    }
  | {
      type: 'remote';
      url: string;
      fileName: string;
      contentType: string;
      attachmentId: string;
      fileSize: number;
    }
  | {
      type: 'forwarded';
      attachmentId: string;
      registrationPending?: boolean;
      registrationIntent?: string;
      fileName: string;
      mimeType: string;
      fileSize: number;
    }
  | {
      type: 'native';
      referenceUrl?: string | null;
      attachmentId: string;
      fileName: string;
      mimeType: string;
      fileSize: number;
    };

export type LocalDraft = {
  key: string;
  accountId: string;
  generation: string;
  revision: number;
  acknowledgedRevision: number;
  latestAttemptId?: string;
  queuedAttemptId?: string;
  /**
   * A discard requested for this revision that the queue has not admitted.
   * The copy stays editable until admission makes it `deleting`. Only an edit
   * withdraws the request; a save of this revision yields to it.
   */
  deleteAttemptId?: string;
  draftId: string;
  threadId?: string;
  serverDraftId?: string;
  serverThreadId?: string;
  inboxId?: string;
  senderEmail?: string;
  content: EmailDraft;
  attachments: LocalDraftAttachment[];
  /** Registration intents cancelled in this server draft generation. */
  removedForwardedAttachments?: ForwardedAttachmentIntent[];
  status: LocalDraftStatus;
  errorCode?: string;
  updatedAt: number;
};

/** Opaque to the normalized cache; only the email adapter interprets it. */
export type DraftAttempt = {
  kind: 'email-draft';
  id: string;
  draftKey: string;
  accountId: string;
  generation: string;
  revision: number;
  operation: 'save' | 'delete';
};

/** Presentation of local persistence and explicit server recovery. */
export type DraftSyncViewState = {
  message: string;
  detail?: string;
  failed: boolean;
  action?: 'retry' | 'retry-discard' | 'reload';
  canKeepEditing: boolean;
};

/** REST sending and scheduling require the latest local revision on the server. */
export function localDraftReadyForDelivery(draft: LocalDraft): boolean {
  return (
    draft.acknowledgedRevision >= draft.revision &&
    !['failed', 'unconfirmed', 'delete-failed', 'deleting'].includes(
      draft.status
    ) &&
    !draft.attachments.some(
      (attachment) => attachment.type === 'local' && !attachment.uploaded
    )
  );
}
