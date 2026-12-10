import type { RecipientSourceFactory } from '@core/user/recipient-source';
import type { LexicalEditor } from 'lexical';
import type { Accessor } from 'solid-js';
import type { MessageOperationSourceFactory } from '../../email-message/context/message-operation-source';
import type { EmailMessage } from '../../email-message/core/email-message';
import type { EmailDraft } from '../core/email-draft';
import type { EmailRecipient } from '../core/email-recipient';
import type { AliasSignature, SenderInbox } from '../core/email-sender';
import type { LocalDraft } from '../core/local-draft';
import type { DraftFormAttachment } from '../primitives/email-form-state';

export interface EmailInbox extends SenderInbox {
  settings: {
    signature?: string | null;
    signature_on_replies_forwards?: boolean | null;
    alias_signatures?: readonly AliasSignature[] | null;
  };
}

/** Identity returned by a successful save or send. Transport envelopes stay in adapters. */
export interface PersistedEmailIdentity {
  /** Present when durable send admission owns this message. */
  sendAttemptId?: string;
  persistence?: 'committed' | 'queued';
  draftId?: string;
  threadId?: string;
  inboxId: string;
}

/**
 * A draft save's identity plus how it landed. `queued`: the durable
 * mutation queue accepted the write under the caller's client handles, which
 * the server may not know yet; REST-only actions cannot use them until a
 * later save commits. Absent means committed.
 */
export interface DraftSaveResult extends PersistedEmailIdentity {
  persistence?: 'committed' | 'queued';
}

/** Server rejection codes for a draft save or delete. None is retried by autosave. */
export type DraftPersistFailureCode =
  | 'DRAFT_ALREADY_SENT'
  | 'NOT_FOUND'
  | 'INBOX_NOT_FOUND'
  | 'UNAUTHORIZED'
  | 'INVALID'
  | 'INVALID_SENDER'
  | 'NEEDS_REAUTH'
  | 'SEND_AS_UNAVAILABLE'
  | 'INTERNAL';

/**
 * A deterministic server rejection of a draft save or delete. Transport
 * failures reject with a plain error and may be retried; this one carries
 * the code so a composer can interpret it (an already-sent draft resets the
 * composer, anything else latches autosave).
 */
export class DraftPersistRejected extends Error {
  constructor(readonly code: DraftPersistFailureCode) {
    super(`Draft persistence rejected: ${code}`);
    this.name = 'DraftPersistRejected';
  }
}

/**
 * A discard refused because another tab wrote text the discarding view never
 * showed. The draft stays; the message is for the person.
 */
export class DraftDiscardChangedElsewhere extends Error {
  constructor() {
    super(
      'This draft changed in another tab. Reopen it to discard the latest version.'
    );
    this.name = 'DraftDiscardChangedElsewhere';
  }
}

/**
 * Client-minted identity for a draft the server has not confirmed. Carried
 * apart from `draft.db_id` (a server id) because only the GraphQL save, queued
 * or foreground, resolves handles to the server's row; a REST save ignores
 * them and mints server ids instead.
 */
export interface DraftClientHandles {
  draftId: string;
  threadId?: string;
}

export interface SaveEmailDraft {
  draft: EmailDraft;
  clientHandles?: DraftClientHandles;
  inboxId?: string;
}
export interface DeleteEmailDraft {
  draftGeneration?: number;
  draftId: string;
  threadId?: string;
  inboxId?: string;
  completingThread?: boolean;
  /**
   * The working-copy version the discarding view showed. The discard covers
   * only it: a newer copy refuses it with `DraftDiscardChangedElsewhere`.
   */
  expectedLocalVersion?: Pick<LocalDraft, 'generation' | 'revision'>;
  /**
   * The composer discarding: only its own edits withdraw the discard while
   * the queue has yet to admit it. A list or card discard names none.
   */
  requestedBy?: string;
}
export interface SendEmailDraft {
  /** Frozen Send Later deadline; omitted uses the server Undo Send delay. */
  sendTime?: string;
  message: EmailDraft;
  clientHandles?: DraftClientHandles;
  /** The exact working-copy version persisted for this submission. */
  expectedLocalVersion?: Pick<LocalDraft, 'generation' | 'revision'>;
  attachmentIds?: string[];
  forwardedAttachmentIds?: string[];
  restoreBodyHtml?: string | null;
  restoreBodyText?: string | null;
  restoreBodyMacro?: string | null;
  inboxId?: string;
  completingThread?: boolean;
}
export interface UploadEmailAttachments {
  draftGeneration?: number;
  draftId: string;
  attachments: File[];
  inboxId?: string;
  onAttachmentAdded?: (file: File, id: string) => void;
  onAttachmentUploaded?: (file: File, id: string) => void;
  onAttachmentUploadFailed?: (file: File) => void;
}
export interface EmailAttachmentChange {
  draftGeneration?: number;
  draftId: string;
  attachmentId: string;
  inboxId?: string;
}

/** The server fenced every delayed commit; the original draft remains editable. */
export class DraftTransferAborted extends Error {}

export interface EmailDraftStorage {
  recoverSynchronization?(): Promise<void>;
  syncAvailability?():
    | 'ready'
    | 'recovering'
    | 'unavailable'
    | 'recovery-required';
  /** Explicit restoration may replace editor content; ordinary cache updates never do. */
  watchRestorations?(
    changed: (restoration: EmailDraftRestoration) => void
  ): () => void;
  /** Reload canonical provider content after an explicit conflict resolution. */
  reloadDraft?(
    draftId: string,
    threadId: string
  ): Promise<EmailMessage | undefined>;
  /** Local acceptance is separate from remote autosave and continues after rejection. */
  saveLocalDraft?(
    input: SaveEmailDraft & {
      attachments: readonly DraftFormAttachment[];
      expectedRevision?: number;
      expectedGeneration?: string;
      /** The composer writing, as named in its discard's `requestedBy`. */
      writer?: string;
    }
  ): Promise<LocalDraft>;
  retryDraft?(draftId: string): Promise<void>;
  /** Drop the working copy of a draft whose server row no longer exists. */
  forgetLocalDraft?(draftId: string): Promise<void>;
  /** Resolve durable local drafts before mounting an editor. */
  readDraft?(
    draftId: string,
    options?: { attachments?: boolean }
  ): Promise<
    | {
        /** Sent records retain mutation identity but never editable content. */
        draft?: EmailMessage;
        persistence: 'committed' | 'queued';
        mutationUuid?: string;
        local?: LocalDraft;
        attachments?: DraftFormAttachment[];
      }
    | undefined
  >;
  /** Notify mounted composers to refresh identity, without reseeding their content. */
  watchDrafts?(
    changed: (settlement?: {
      mutationUuid?: string;
      failed: boolean;
      code?: DraftPersistFailureCode;
    }) => void
  ): () => void;
  transferDraft(input: {
    draftGeneration?: number;
    operationId: string;
    draftId: string;
    sourceInboxId: string;
    destinationInboxId: string;
  }): Promise<{
    draftId: string;
    threadId: string;
    attachments: EmailMessage['attachments_draft'];
  }>;
  saveDraft(
    input: SaveEmailDraft & { waitForCommit?: boolean }
  ): Promise<DraftSaveResult>;
  /**
   * Records a discard before the composer waits for its saves, so it is not
   * lost if the page closes meanwhile; `deleteDraft` then carries it out.
   */
  requestDiscard?(
    input: Pick<
      DeleteEmailDraft,
      'draftId' | 'threadId' | 'expectedLocalVersion' | 'requestedBy'
    >
  ): Promise<void>;
  deleteDraft(input: DeleteEmailDraft): Promise<void>;
  restoreDraft(input: {
    draftId: string;
    threadId?: string;
    draft?: Omit<EmailDraft, 'body_html'>;
    html?: string;
    inboxId?: string;
  }): Promise<void>;
}

export interface EmailDraftRestoration {
  draftId: string;
  originalDraftId: string;
  threadId: string;
  inboxId?: string;
  replyingToId?: string | null;
  includeSignature?: boolean | null;
}

export interface EmailAttachmentStorage {
  completeAttachment(input: EmailAttachmentChange): Promise<void>;
  uploadAttachments(input: UploadEmailAttachments): Promise<void>;
  addForwardedAttachments(input: {
    draftGeneration?: number;
    draftId: string;
    attachments: { attachmentId: string }[];
    inboxId?: string;
  }): Promise<void>;
  removeAttachment(input: EmailAttachmentChange): Promise<void>;
  removeForwardedAttachment(input: EmailAttachmentChange): Promise<void>;
}

/** An approved immediate send the thread read may not show yet. */
export interface OutgoingEmail {
  sendAttemptId: string;
  /** The approved draft's handles and, once accepted, the server's message id. */
  messageIds: string[];
  threadIds: string[];
  inboxId: string;
  /** The provider confirmed delivery, so a fresh thread read shows it. */
  delivered: boolean;
  /** When the server sends it, at the end of its undo window, once it accepted it. */
  sendTime?: string;
  message: Pick<
    EmailMessage,
    | 'to'
    | 'cc'
    | 'bcc'
    | 'subject'
    | 'body_text'
    | 'body_macro'
    | 'body_html_sanitized'
    | 'replying_to_id'
  >;
}

/**
 * One queued send as this device's outbox last recorded it. `accepted` is
 * cancellable until the server's `undoUntil`; `pending` covers waiting,
 * delivering, and cancellation in progress. `untracked` means the send left
 * the outbox and the server could not say whether it was delivered.
 */
export type EmailSendProgress =
  | { state: 'pending' }
  | { state: 'accepted'; undoUntil: string }
  | { state: 'sent' }
  | { state: 'failed' }
  | { state: 'cancelled' }
  | { state: 'unconfirmed' }
  | { state: 'untracked' };

/** A send the outbox holds, keyed as the server knows its attempt. */
export type QueuedSend = { sendAttemptId: string; inboxId: string };

/**
 * Set when the service cancelled a schedule but this device could not put the
 * draft back; the service keeps the draft, so it is in Drafts.
 */
export type EmailUnscheduled =
  | { draftRestored: false; cause: unknown }
  | undefined;

export interface EmailDelivery {
  /** Whether sends can be persisted and replayed without connectivity. */
  queueActive?: (inboxId?: string) => boolean;
  /** Persisted locks, scoped to the composing surface's owner. */
  sendLocked?: (draftId: string | undefined) => boolean;
  /**
   * Durable sends on their way; cancelled, failed and scheduled sends are
   * excluded. A send that leaves the queue before it was read delivered stays
   * until a status check answers, and once more if it was delivered.
   */
  outgoing?: () => OutgoingEmail[];
  /** Emits only changed progress and stops after a final outcome or when the send leaves this device. */
  watchSend?(
    sendAttemptId: string,
    changed: (progress: EmailSendProgress) => void
  ): () => void;
  /** Reports the server's id for the send's thread once the server accepts it. */
  watchSentThread?(
    send: QueuedSend,
    found: (threadId: string) => void
  ): () => void;
  sendMessage(input: SendEmailDraft): Promise<PersistedEmailIdentity>;
  unschedule(input: {
    draftGeneration?: number;
    draftId: string;
    threadId?: string;
    inboxId?: string;
  }): Promise<EmailUnscheduled>;
  schedule(
    input: {
      draftId: string;
      threadId?: string;
      sendTime: string;
      draftGeneration?: number;
      includeSignature?: boolean;
    },
    inboxId?: string
  ): Promise<void>;
  archive(
    input: { threadId: string; value: boolean },
    inboxId?: string
  ): Promise<void>;
  undoSend(input: {
    sendAttemptId?: string;
    threadId?: string;
    draftId: string;
    inboxId: string | undefined;
    onUndone: (result?: { draftRestored: boolean }) => Promise<void> | void;
  }): Promise<void>;
}

/**
 * The working-copy version a send from this browser carried. Absent when the
 * draft was sent from another device.
 */
export type SentWorkingCopy = Pick<LocalDraft, 'generation' | 'revision'>;

export type EmailDraftLifecycleState =
  | {
      type: 'editing';
      draftId: string;
      threadId: string;
      inboxId: string;
      observedAt: number;
    }
  | {
      type: 'scheduled';
      draftId: string;
      threadId: string;
      inboxId: string;
      sendTime: string;
      deliveryStatus?: 'pending' | 'sending' | 'failed' | 'unconfirmed';
      observedAt: number;
    }
  | {
      type: 'sent';
      draftId: string;
      threadId: string;
      inboxId: string;
      sentCopy?: SentWorkingCopy;
      observedAt: number;
    }
  | {
      type: 'missing';
      draftId: string;
      threadId: string;
      inboxId?: string;
      observedAt: number;
    };

export interface EmailDraftLifecycleSource {
  observe(input: {
    draftId: Accessor<string | null | undefined>;
    threadId: Accessor<string | null | undefined>;
    inboxId: Accessor<string | undefined>;
  }): {
    state: Accessor<EmailDraftLifecycleState | undefined>;
    /** Prior observations stay invalid after failure until a fresh read succeeds. */
    refresh(): Promise<EmailDraftLifecycleState | undefined>;
    /** Read one captured identity even if the observing composer has navigated away. */
    refreshIdentity?(input: {
      draftId: string;
      threadId: string;
      inboxId?: string;
    }): Promise<EmailDraftLifecycleState | undefined>;
  };
}

export interface EmailComposeFeedback {
  feedback: {
    success(
      message: string,
      options?: ComposeNoticeOptions
    ): number | undefined;
    failure(
      message: string,
      options?: ComposeNoticeOptions
    ): number | undefined;
    alert(message: string, options?: ComposeNoticeOptions): number | undefined;
    /** Work in progress, such as a send under way. */
    loading(
      message: string,
      options?: ComposeNoticeOptions
    ): number | undefined;
    dismiss(id: number): void;
  };
  /** A modal notice with a single acknowledgement; resolves when dismissed. */
  blockingNotice(input: { title: string; body: string }): Promise<void>;
  /** A modal choice; resolves true only when the user confirms. */
  confirm(input: {
    title: string;
    body: string;
    confirmLabel: string;
  }): Promise<boolean>;
  reportError(error: unknown): void;
}

/** Best-effort device connectivity; a false negative surfaces as the guarded action's own failure. */
export interface EmailConnectivity {
  looksOffline(): boolean;
}

export interface EmailComposeAccounts {
  inboxes: Accessor<EmailInbox[]>;
  loading: Accessor<boolean>;
  failed: Accessor<boolean>;
  primaryId: Accessor<string | undefined>;
}

/** View wiring; controllers do not receive these presentation capabilities. */
export interface EmailComposePresentation {
  prepareSignatureLinks(root: ShadowRoot): void;
  isTouch: Accessor<boolean>;
  isMobile: Accessor<boolean>;
  scheduleEnabled: boolean;
}

/** A file stored as a Macro document, as a body link names it. */
export interface UploadedDocument {
  documentId: string;
  name: string;
  blockName: string;
}

export interface EmailEditorFiles {
  readDroppedFiles: import('./editor-capabilities').ComposeBodyActions['readDroppedFiles'];
  makePublic(id: string): void;
  /** Stores files as documents; resolves with the ones that succeeded after reporting the rest. */
  uploadDocuments(files: File[]): Promise<UploadedDocument[]>;
  uploadEditorFiles(input: {
    editor: LexicalEditor | undefined;
    sourceId?: string;
    files: FileSystemFileEntry[];
    directories: FileSystemDirectoryEntry[];
    dropEvent?: DragEvent;
    onUploaded(ids: string[]): void;
    /** Videos, which email clients drop from HTML; callers attach them instead of inlining. */
    onVideos?(files: File[]): void;
  }): void;
}

/** Opens a calendar event drafted from an email. */
export interface EmailCalendarEvents {
  open(email: { subject: string; guests: string[]; text: string }): boolean;
}

export type EmailRecipientSourceFactory = RecipientSourceFactory<
  EmailRecipient['kind']
>;

/** Production composition groups capabilities for views to wire into their consumers. */
export interface EmailComposeContext {
  /** Absent where the composer has no calendar, such as isolated tests. */
  calendarEvents?: EmailCalendarEvents;
  operations?: MessageOperationSourceFactory;
  drafts: EmailDraftStorage;
  attachmentStorage: EmailAttachmentStorage;
  delivery: EmailDelivery;
  draftLifecycle: EmailDraftLifecycleSource;
  notices: EmailComposeFeedback;
  accounts: EmailComposeAccounts;
  connectivity: EmailConnectivity;
  presentation: EmailComposePresentation;
  editorFiles: EmailEditorFiles;
  viewerEmail: Accessor<string | undefined>;
  /** Explicit host-scoped extras, never the full personal directory. */
  recipients: Accessor<EmailRecipient[]>;
  /** Each open To/Cc/Bcc selector owns its personal suggestion source. */
  createRecipientSource: EmailRecipientSourceFactory | undefined;
  recipientName(id: string): string;
  recordMention(sourceId: string, targetId: string): void;
}

export interface ComposeNoticeOptions {
  subtext?: string;
  duration?: number;
  persistent?: boolean;
  /** An open notice this one changes in place, keeping its id. */
  replace?: number;
  /** Keeps an earlier notice with the same message instead of replacing it. */
  stack?: boolean;
  /** Runs once the notice closes, however it closes. */
  onDismiss?: () => void;
  /** `kind` picks the action's icon; actions default to undo. */
  actions?: {
    label: string;
    onClick: () => void;
    kind?: 'undo' | 'open' | 'save';
    variant?: 'primary' | 'secondary';
  }[];
}
export interface EmailComposeHost {
  focusSibling?: (direction: 'next' | 'prev') => boolean;
  showThread?: (id: string) => void;
  showDraft?: (id: string) => void;
  /** A From switch moved the draft to a new id and thread; the old ones are gone. */
  showMovedDraft?: (moved: { draftId: string; threadId: string }) => void;
  /** The draft a reload should reopen, or undefined when there is none. */
  recordDraft?: (draftId: string | undefined) => void;
  goBack?: () => void;
  registerBack?: (handler: () => boolean) => void;
}
export interface EmailUndoHandle {
  id: string;
  undo(callbacks?: {
    onSuccess?: () => void;
    onError?: (error: Error) => void;
    onSettled?: () => void;
  }): Promise<void>;
  dispose(): void;
}
