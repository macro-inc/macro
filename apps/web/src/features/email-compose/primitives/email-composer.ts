import { attachmentLimitBytes } from '@app/features/email-compose/core/constants';
import { startUiOperation } from '@app/observability/ui-operation';
import { setEditorStateFromHtml } from '@core/component/LexicalMarkdown/utils/setEditorStateFromHtml';
import { fireAndForget } from '@core/util/fireAndForget';
import { $generateHtmlFromNodes } from '@lexical/html';
import * as EmailValidator from 'email-validator';
import type { LexicalEditor } from 'lexical';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
  untrack,
} from 'solid-js';
import { unwrap } from 'solid-js/store';
import type { MessageOperationSourceFactory } from '../../email-message/context/message-operation-source';
import type {
  EmailContact,
  EmailMessage,
} from '../../email-message/core/email-message';
import {
  operationBlocksDiscard,
  operationBlocksEditing,
  operationBlocksInboxSwitch,
  operationBlocksSending,
  operationSending,
} from '../../email-message/core/message-operation';
import {
  DraftDiscardChangedElsewhere,
  type EmailAttachmentStorage,
  type EmailComposeAccounts,
  type EmailComposeFeedback,
  type EmailComposeHost,
  type EmailConnectivity,
  type EmailDelivery,
  type EmailDraftLifecycleSource,
  type EmailDraftStorage,
  type EmailEditorFiles,
  type PersistedEmailIdentity,
  type QueuedSend,
} from '../context/compose-capabilities';
import { draftEditorHtml } from '../core/draft-editor-html';
import type { EmailRecipient } from '../core/email-recipient';
import { fromInboxOptions, signatureForSender } from '../core/email-sender';
import { plainTextToHtml } from '../core/plain-text-to-html';
import { convertEmailRecipientToContactInfo } from '../core/recipient-conversion';
import type {
  ComposeState,
  ComposeValidationError,
} from '../primitives/compose-view-state';
import type { EmailFormRecipients } from '../primitives/email-form-state';
import {
  createEmailFormState,
  type DraftFormAttachment,
} from '../primitives/email-form-state';
import {
  $selectEndOfNote,
  clearEmailBody,
  hasDraftContent,
  prepareEmailBody,
} from '../primitives/prepare-email-body';
import { endUndoSend } from '../primitives/undo-send-claim';
import { partitionByAttachmentLimit } from './attachment-limit';
import { createAttachmentLinkOffer } from './attachment-links';
import {
  createAttachmentPersistence,
  refuseAttachmentsOffline,
} from './attachment-persistence';
import { createDraftAutosave } from './draft-autosave';
import { observeDraftIdentity } from './draft-identity';
import {
  createAlreadySentSettlement,
  createDraftPersistence,
  createRemovedCopySettlement,
  deleteDraftForDiscard,
  type KeptAsNewDraftReason,
  recordKeptAsNewDraft,
  type SentDraft,
} from './draft-persistence';
import { observeDraftRestoration } from './draft-restoration';
import { createDraftSaveNotice } from './draft-save-notice';
import { createDraftSession } from './draft-session';
import { createDraftTransfer } from './draft-transfer';
import { createEmailSendSchedule } from './email-send-schedule';
import { announceQueuedSend } from './queued-send-notice';
import {
  pendingInlineMedia,
  refuseSend,
  sendRefusalAfterSave,
  sendRefusalBeforeSave,
} from './send-readiness';
import { createEmailUndoStore } from './undo-store';

type UndoComposeSnapshot = {
  senderEmail?: string;
  draftId: string;
  threadId?: string;
  inboxId?: string;
  recipients: EmailFormRecipients;
  subject: string;
  bodyHtml: string;
  attachments: DraftFormAttachment[];
  includeSignature: boolean;
};

const composeUndo = createEmailUndoStore<UndoComposeSnapshot>();

/** Undo content is the only valid in-memory fallback for reopening by ID. */
export function hasComposeUndo(draftId: string): boolean {
  return composeUndo.peek(draftId) !== undefined;
}

export type EmailComposerOptions = {
  operations?: MessageOperationSourceFactory;
  drafts: EmailDraftStorage;
  attachmentStorage: EmailAttachmentStorage;
  delivery: EmailDelivery;
  draftLifecycle: EmailDraftLifecycleSource;
  notices: EmailComposeFeedback;
  accounts: EmailComposeAccounts;
  connectivity: EmailConnectivity;
  editorFiles: Pick<EmailEditorFiles, 'uploadDocuments' | 'makePublic'>;
  viewerEmail: Accessor<string | undefined>;
  recipients: Accessor<EmailRecipient[]>;
  recipientName(id: string): string;
  host?: EmailComposeHost;
  draft?: EmailMessage;
  localDraft?: import('../core/local-draft').LocalDraft;
  localAttachments?: DraftFormAttachment[];
  /** Identity for a composer reopened from a local undo snapshot. */
  draftId?: string;
  draftPersistence?: 'committed' | 'queued';
  recipientOptions?: Accessor<EmailRecipient[]>;
  onRecipientsChange?: (recipients: EmailRecipient[]) => void;
  /** Prefill for the To field (e.g. from an intercepted mailto: link). Ignored when editing an existing draft. */
  initialTo?: string[];
  /** Initial sending inbox for new messages. Existing drafts retain their sender. */
  initialInboxId?: string;
  /** Prefill for the subject of a new message. */
  initialSubject?: string;
  /** Prefill for the body of a new message, as plain text. */
  initialBodyText?: string;
  /**
   * Files the app generated for a new message, such as an event's `.ics`.
   * They attach as picked files do once the editor holds the body; like the
   * other prefills, they are not an edit, so no draft exists until the user
   * changes something.
   */
  initialAttachments?: File[];
};

export function createEmailComposer(props: EmailComposerOptions) {
  const initialDraftId = props.draft?.db_id ?? props.draftId;
  // Only the compose view an undo reopens restores its snapshot; the thread
  // view's composer for the same, still scheduled draft must leave it be.
  const restoredSnapshot =
    props.draftId && !props.draft ? composeUndo.take(props.draftId) : undefined;
  // Undo just reopened this draft, whether from its snapshot or the draft the
  // send queue restored: it opens where the user left off.
  let resumesUndoneSend =
    (props.draftId
      ? composeUndo.recentlyReopened(props.draftId)
      : undefined) !== undefined || restoredSnapshot !== undefined;

  const form = createEmailFormState(
    {
      viewerEmail: props.viewerEmail,
      inboxes: props.accounts.inboxes,
    },
    initialDraftId
      ? {
          type: 'draft',
          messageId: initialDraftId,
        }
      : undefined,
    {
      getMessageById: () => props.draft,
      getDraftForMessageReply: () => undefined,
      onRecipientsChange: props.onRecipientsChange,
    }
  );

  if (!initialDraftId && props.initialInboxId) {
    form.setSelectedInbox(props.initialInboxId);
  }

  if (!initialDraftId && props.initialSubject) {
    form.setSubject(props.initialSubject);
  }

  if (props.localAttachments) {
    form.attachments.clear();
    for (const attachment of props.localAttachments)
      form.attachments.add(attachment);
  }
  const primaryInboxId = props.accounts.primaryId;
  const link = createMemo(() => {
    const inboxes = props.accounts.inboxes();
    if (inboxes.length === 0) return undefined;
    // An explicit or captured sender must resolve before sending from that account.
    const selectedInboxId = form.selectedInboxId();
    if (selectedInboxId !== undefined) {
      return inboxes.find((inbox) => inbox.id === selectedInboxId);
    }
    const targetId = props.draft?.link_id ?? primaryInboxId();
    return inboxes.find((inbox) => inbox.id === targetId) ?? inboxes[0];
  });

  const activeInboxId = () => link()?.id;

  // The From address's saved signature (empty when neither it nor its inbox
  // has one). New emails include it by default; the preview's dismiss drops it
  // for this one message. The backend injects it on send (see
  // include_signature below); the FE only renders the preview and signals an
  // explicit dismiss.
  const signature = () =>
    signatureForSender(
      link()?.settings,
      form.senderEmail() ?? link()?.email_address
    );
  const [includeSignature, setIncludeSignature] = createSignal(true);
  const [draftGeneration, setDraftGeneration] = createSignal(
    props.localDraft?.content.draft_generation ??
      props.draft?.draft_generation ??
      0
  );

  const hasInboxError = createMemo(() => {
    if (props.accounts.loading()) return false;
    return props.accounts.failed() || props.accounts.inboxes().length === 0;
  });

  const destinationOptions = props.recipients;

  const [editor, setEditor] = createSignal<LexicalEditor | undefined>();
  const [content, setContent] = createSignal('');
  const [restoring, setRestoring] = createSignal(false);
  const [restoredBodyHtml, setRestoredBodyHtml] = createSignal<string>();
  // The selected sender can change before the server migrates the draft.
  // Lifecycle reads always use one complete persisted identity.
  const session = createDraftSession(
    initialDraftId
      ? {
          draftId: initialDraftId,
          threadId: restoredSnapshot?.threadId ?? props.draft?.thread_db_id,
          persistence: props.draftPersistence,
          inboxId: restoredSnapshot?.inboxId ?? props.draft?.link_id,
        }
      : undefined
  );
  if (
    props.localDraft &&
    ['failed', 'unconfirmed', 'delete-failed'].includes(props.localDraft.status)
  )
    session.dispatch({
      type: 'rejected',
      epoch: session.epoch(),
      code: 'INTERNAL',
    });
  const currentDraftId = session.draftId;
  const [sentDraftId, setSentDraftId] = createSignal<string>();
  const currentThreadId = session.threadId;
  // A reload reopens the draft this composer opened, which this device can
  // read even while its save is queued. A draft the composer creates or moves
  // to is recorded only once the server confirms it.
  const confirmedDraftId = createMemo<string | undefined>((previous) => {
    const identity = session.identity();
    if (identity.kind === 'none') return undefined;
    return session.serverConfirmed() ? identity.draftId : previous;
  }, initialDraftId);
  createEffect(
    on(confirmedDraftId, (draftId) => props.host?.recordDraft?.(draftId))
  );
  const sendLocked = () =>
    props.delivery.sendLocked?.(currentDraftId() ?? sentDraftId()) ?? false;
  observeDraftIdentity({
    storage: props.drafts,
    session,
    notices: props.notices,
    recover: () => {
      if (persistencePaused()) return;
      if (props.drafts.retryDraft) {
        void retryDraft().catch(props.notices.reportError);
      } else
        detachFromObsoleteDraft(
          'save-rejected',
          persistence.unsavedEdits(editVersion),
          'Saving your edits as a new draft.'
        );
    },
    onAlreadySent: handleAlreadySent,
    onConfirmed: async () => {
      if (
        sendLocked() ||
        schedule.state().type === 'scheduled' ||
        !session.autosaveAllowed() ||
        props.connectivity.looksOffline()
      )
        return false;
      const draftId = session.draftId();
      if (draftId && session.serverConfirmed())
        await attachmentPersistence.upload(draftId);
    },
    onAcknowledged: (local) => persistence.acknowledged(local),
  });
  const persistedInboxId = session.inboxId;
  const [movingInbox, setMovingInbox] = createSignal(false);
  let draftTransfer: ReturnType<typeof createDraftTransfer> | undefined;
  let identityVersion = 0;
  let editVersion = 0;
  const lifecycle = props.draftLifecycle.observe({
    draftId: () => (session.serverConfirmed() ? currentDraftId() : undefined),
    threadId: currentThreadId,
    inboxId: persistedInboxId,
  });

  const attachmentPersistence = createAttachmentPersistence({
    draftGeneration,
    confirmRemoval: !!props.drafts.saveLocalDraft,
    allowed: () =>
      !sendLocked() &&
      schedule.state().type !== 'scheduled' &&
      !props.connectivity.looksOffline(),
    services: props.attachmentStorage,
    attachments: form.attachments,
    draftId: () =>
      session.identity().kind === 'server' ? currentDraftId() : undefined,
    inboxId: persistedInboxId,
  });

  // Restore form state from undo-send snapshot if available
  if (restoredSnapshot) {
    session.dispatch({
      type: 'seeded',
      draftId: restoredSnapshot.draftId,
      threadId: restoredSnapshot.threadId,
      inboxId: restoredSnapshot.inboxId,
    });
    form.setSelectedInbox(
      restoredSnapshot.inboxId,
      restoredSnapshot.senderEmail
    );
    form.setRecipients('to', restoredSnapshot.recipients.to);
    form.setRecipients('cc', restoredSnapshot.recipients.cc);
    form.setRecipients('bcc', restoredSnapshot.recipients.bcc);
    form.setSubject(restoredSnapshot.subject);
    form.attachments.replace(restoredSnapshot.attachments);
    setIncludeSignature(restoredSnapshot.includeSignature);
  }

  if (!initialDraftId && props.initialTo?.length) {
    form.setRecipients(
      'to',
      props.initialTo.map((email) => ({
        kind: 'custom' as const,
        id: `macro|${email}`,
        data: {
          id: `macro|${email}`,
          email,
          invalid: !EmailValidator.validate(email),
        },
      }))
    );
  }

  // --- Draft persistence ---

  function collectDraft() {
    const prepared = prepareEmailBody(editor());
    if (!prepared) {
      props.notices.reportError(
        new Error('Unable to prepare email body for draft collection.')
      );
      return null;
    }
    if (
      !hasDraftContent(
        prepared.hasWrittenContent,
        form.subject(),
        form.attachments.list().length,
        form.recipients().to.length +
          form.recipients().cc.length +
          form.recipients().bcc.length
      )
    ) {
      return null;
    }
    // Retain the inbox and address together on the first draft capture, before
    // either can disappear from the usable catalog. Explicit sender changes
    // replace this same form identity before capturing their next draft.
    const currentLink = link();
    if (currentLink)
      form.retainSender(
        currentLink.id,
        form.senderEmail() ?? currentLink.email_address
      );
    return {
      sender_email: form.senderEmail(),
      bcc: form.recipients().bcc.map(convertEmailRecipientToContactInfo),
      body_html: prepared.bodyHtml,
      cc: form.recipients().cc.map(convertEmailRecipientToContactInfo),
      subject: form.subject(),
      to: form.recipients().to.map(convertEmailRecipientToContactInfo),
      include_signature: includeSignature() ? undefined : false,
      draft_generation: draftGeneration(),
    };
  }

  async function reportPersistenceFailure(
    error: unknown,
    operation: 'save' | 'delete'
  ) {
    props.notices.reportError(error);
    const failureMessage =
      operation === 'save' && props.drafts.saveLocalDraft
        ? 'Draft could not be synced'
        : `Failed to ${operation} draft`;
    if (!session.serverConfirmed()) {
      // A best-effort pre-send save may fail while delivery still succeeds.
      // Background saves and explicit draft actions report their own failure.
      if (schedule?.pending() || !submitting()) {
        props.notices.feedback.failure(failureMessage);
      }
      return;
    }
    let state;
    try {
      state = await lifecycle.refresh();
    } catch (refreshError) {
      props.notices.reportError(refreshError);
    }
    if (
      state &&
      state.draftId === currentDraftId() &&
      state.threadId === currentThreadId() &&
      state.inboxId === persistedInboxId()
    ) {
      if (state.type !== 'editing') {
        // Abort an awaiting Send directly. The reactive lifecycle effect may
        // apply this observation after the save rejection resumes.
        identityVersion += 1;
      }
      if (state.type === 'sent') {
        props.notices.feedback.alert(
          'This scheduled email was sent. Your composer has been updated.'
        );
        return;
      }
    }
    props.notices.feedback.failure(failureMessage);
  }

  function handleAlreadySent() {
    // Abort an awaiting Send directly, as a failed save that reads the draft
    // as sent does.
    identityVersion += 1;
    autosave.cancel();
    fireAndForget(settleAlreadySent(), 'email-compose');
  }

  const persistence = createDraftPersistence({
    draftGeneration,
    session,
    drafts: props.drafts,
    attachments: attachmentPersistence,
    localDraft: props.localDraft,
    mintThreadHandle: true,
    onAlreadySent: handleAlreadySent,
  });

  async function persistDraft({
    draft: draftToSave,
    inboxId,
    generation,
    revision,
    waitForCommit,
  }: {
    draft: ReturnType<typeof collectDraft>;
    inboxId: string | undefined;
    generation: number;
    revision: number;
    attachments: readonly DraftFormAttachment[];
    waitForCommit?: boolean;
  }) {
    if (generation !== identityVersion) return;
    try {
      if (!draftToSave) {
        await persistence.remove({ inboxId });
        if (generation === identityVersion) persistence.saved(revision);
        return;
      }
      const saved = await persistence.save({
        draft: draftToSave,
        inboxId,
        waitForCommit,
      });
      if (generation !== identityVersion || !saved) return;
      if (saved.persistence !== 'queued') persistence.saved(revision);
      return saved.draftId;
    } catch (error) {
      if (generation === identityVersion)
        await reportPersistenceFailure(error, draftToSave ? 'save' : 'delete');
      throw error;
    }
  }

  // Edits since the composer opened; an untouched existing draft can be
  // left without the keep-or-delete prompt.
  const [draftDirty, setDraftDirty] = createSignal(false);

  const [sendPhase, setSendPhase] = createSignal<
    'idle' | 'preparing' | 'sending'
  >('idle');
  const submitting = () => sendPhase() !== 'idle';
  let sendOperationVersion = 0;
  const [discarding, setDiscarding] = createSignal(false);
  const [completed, setCompleted] = createSignal(false);
  const [terminalState, setTerminalState] = createSignal<
    'sent' | 'missing' | undefined
  >();
  let schedule: ReturnType<typeof createEmailSendSchedule>;
  const operationSource = props.operations?.(
    () => (session.serverConfirmed() ? currentDraftId() : undefined),
    currentThreadId
  );
  const currentOperation = () => {
    const live = operationSource?.operation();
    // The opened draft's operation stops applying once a discard drops it.
    return live === undefined && currentDraftId() === props.draft?.db_id
      ? props.draft?.operation
      : live;
  };
  const deliveryBlocked = () =>
    operationSource?.needsReload?.() ||
    operationBlocksSending(currentOperation());
  // A move to another inbox waits for the last one to finish on the server,
  // unless this composer is retrying that move itself.
  const inboxSwitchBlocked = () =>
    !draftTransfer?.pending() &&
    (operationSource?.needsReload?.() ||
      operationBlocksInboxSwitch(currentOperation()));
  const operationBlocked = () =>
    operationSource?.needsReload?.() ||
    operationBlocksEditing(currentOperation());
  const composerBusy = () =>
    restoring() ||
    sendLocked() ||
    submitting() ||
    discarding() ||
    movingInbox() ||
    !!draftTransfer?.pending() ||
    completed() ||
    schedule?.pending() ||
    schedule?.state().type === 'scheduled';
  const editingPaused = () => operationBlocked() || composerBusy();
  // Until the composer settles a draft the server says was sent, edits still
  // count, so it can keep what the sent message lacks, but nothing is saved.
  const persistencePaused = () => editingPaused() || session.alreadySent();
  // A mailbox conflict or unconfirmed write locks editing, not discarding.
  const discardBlocked = () =>
    composerBusy() ||
    !!operationSource?.needsReload?.() ||
    operationBlocksDiscard(currentOperation());

  const autosave = createDraftAutosave<
    Parameters<typeof persistDraft>[0],
    string | undefined
  >({
    ...createDraftSaveNotice(props.notices.feedback),
    // Capturing must not subscribe the provider that mounted this composer;
    // retaining the sender would otherwise reenter that mount.
    capture: () =>
      untrack(() => ({
        draft: collectDraft(),
        // Losing access pauses sending, but must not move later local edits to
        // the adapter's primary inbox under the same saved draft identity.
        inboxId: form.selectedInboxId() ?? persistedInboxId(),
        generation: identityVersion,
        revision: editVersion,
        attachments: [...form.attachments.list()],
      })),
    persist: persistDraft,
    saveLocalSnapshot: async (snapshot) => {
      if (snapshot.generation !== identityVersion) return;
      await persistence
        .saveLocally({
          draft: snapshot.draft,
          inboxId: snapshot.inboxId,
          attachments: snapshot.attachments,
          edit: snapshot.revision,
        })
        .catch(async (error: unknown) => {
          // Another tab discarded or removed this draft's copy.
          if (!(await settleRemovedCopy(error, snapshot.generation)))
            throw error;
        });
    },
    paused: persistencePaused,
  });
  observeDraftRestoration({
    storage: props.drafts,
    accepts: (change) =>
      [change.draftId, change.originalDraftId].includes(
        currentDraftId() ?? sentDraftId() ?? ''
      ),
    ready: () => !sendLocked(),
    version: () => `${identityVersion}:${editVersion}:${session.epoch()}`,
    cancelPendingSave: () => {
      identityVersion += 1;
      sendOperationVersion += 1;
      setSendPhase('idle');
      autosave.cancel();
    },
    setPending: setRestoring,
    restore: (draft, change, restoredPersistence, local, attachments) => {
      persistence.restored(local, {
        edit: editVersion,
        persistence: restoredPersistence,
      });
      setDraftGeneration(draft.draft_generation ?? 0);
      session.dispatch({
        type: 'seeded',
        draftId: draft.db_id,
        threadId: draft.thread_db_id,
        inboxId: draft.link_id,
        persistence: restoredPersistence,
      });
      form.restoreDraft(draft);
      if (attachments) form.attachments.replace(attachments);
      setIncludeSignature(change.includeSignature !== false);
      const bodyHtml =
        draftEditorHtml(draft) ?? plainTextToHtml(draft.body_text ?? '');
      setRestoredBodyHtml(bodyHtml);
      const currentEditor = editor();
      if (currentEditor) setEditorStateFromHtml(currentEditor, bodyHtml);
      setDraftDirty(false);
      setSentDraftId(undefined);
      setCompleted(false);
    },
    reportError: props.notices.reportError,
  });

  const saveForSchedule = async () => {
    if (deliveryBlocked()) return undefined;
    return persistence.confirmed(
      await autosave.save({
        draft: collectDraft(),
        waitForCommit: true,
        inboxId: activeInboxId(),
        generation: identityVersion,
        revision: editVersion,
        attachments: [...form.attachments.list()],
      })
    );
  };

  schedule = createEmailSendSchedule({
    draftGeneration,
    delivery: props.delivery,
    notices: props.notices,
    initialScheduledTime: props.draft?.scheduled_send_time
      ? new Date(props.draft.scheduled_send_time)
      : undefined,
    initialDeliveryStatus: props.draft?.scheduled_send_status ?? undefined,
    draftId: currentDraftId,
    saveDraft: saveForSchedule,
    threadId: currentThreadId,
    inboxId: activeInboxId,
    includeSignature: () => (includeSignature() ? undefined : false),
    generation: () =>
      `${identityVersion}:${editVersion}:${activeInboxId() ?? ''}`,
    lifecycleState: lifecycle.state,
    reconcile: lifecycle.refresh,
    reconcileIdentity: lifecycle.refreshIdentity,
    onScheduleUndone: async ({ draftId, threadId, inboxId }) => {
      session.dispatch({ type: 'schedule-cancelled' });
      setCompleted(false);
      await restoreAfterUndoSend(draftId, threadId, inboxId);
    },
    onViewScheduled: ({ draftId, threadId }) => {
      if (threadId) props.host?.showThread?.(threadId);
      else props.host?.showDraft?.(draftId);
    },
  });
  const cancelSchedule = async () => {
    if (sendLocked() || restoring()) return false;
    if (!(await schedule.cancel())) return false;
    session.dispatch({ type: 'schedule-cancelled' });
    // An in-place schedule marked the composer complete; a host that keeps it
    // mounted must get an editable draft back, as Undo does.
    setCompleted(false);
    return true;
  };
  const markDirtyAndScheduleSave = () => {
    if (editingPaused()) return;
    editVersion += 1;
    setDraftDirty(true);
    autosave.schedule();
  };

  // --- Attachment handling ---

  const attachmentLinks = createAttachmentLinkOffer({
    editor,
    canEdit: () =>
      !persistencePaused() && terminalState() === undefined && !hasInboxError(),
    version: () =>
      `${identityVersion}:${session.epoch()}:${activeInboxId() ?? ''}`,
    notices: props.notices,
    editorFiles: props.editorFiles,
  });

  const addAttachments = async (files: File[], { edit }: { edit: boolean }) => {
    if (persistencePaused()) return;
    if (await refuseAttachmentsOffline(props.connectivity, props.notices))
      return;
    if (persistencePaused()) return;
    const limit = attachmentLimitBytes(
      props.accounts.inboxes().find((inbox) => inbox.id === activeInboxId())
        ?.provider
    );
    const { attachable, oversized } = partitionByAttachmentLimit(
      files,
      form.attachments.list(),
      limit
    );
    for (const file of attachable) {
      form.attachments.add({ type: 'local', file });
    }
    if (edit && attachable.length > 0) markDirtyAndScheduleSave();
    try {
      await attachmentLinks.share(oversized, limit);
    } catch (error) {
      props.notices.reportError(error);
    }
  };
  const handleAddAttachments = (files: File[]) =>
    addAttachments(files, { edit: true });

  // Generated files wait for the editor, which a link offer writes into, and
  // for the composer to accept attachments: the outbox locks it until it loads.
  const [initialAttachmentsPending, setInitialAttachmentsPending] =
    createSignal(false);
  let editorInitialized = false;
  let resumeTimer: ReturnType<typeof setTimeout> | undefined;
  onCleanup(() => clearTimeout(resumeTimer));
  const handleEditorInitialized = (initialized: LexicalEditor) => {
    addInitialAttachments();
    if (!resumesUndoneSend) return;
    resumesUndoneSend = false;
    // Undo hands the keyboard back at the end of the message, not in To. The
    // caret commits with the focus, which moves the browser's caret.
    resumeTimer = setTimeout(() => {
      initialized.update(() => $selectEndOfNote(undefined));
      initialized.focus();
    }, 0);
  };
  const addInitialAttachments = () => {
    if (editorInitialized) return;
    editorInitialized = true;
    if (!initialDraftId && props.initialAttachments?.length)
      setInitialAttachmentsPending(true);
  };
  createEffect(
    on(
      () => initialAttachmentsPending() && !persistencePaused(),
      (ready) => {
        if (!ready) return;
        setInitialAttachmentsPending(false);
        fireAndForget(
          addAttachments(props.initialAttachments ?? [], { edit: false }),
          'email-compose'
        );
      }
    )
  );

  const handleRemoveAttachment = async (attachment: DraftFormAttachment) => {
    if (persistencePaused()) return;
    try {
      if (!(await attachmentPersistence.remove(attachment))) return;
      markDirtyAndScheduleSave();
    } catch (error) {
      props.notices.reportError(error);
    }
  };

  // --- Content change ---

  let firstChangeConsumed = false;
  const onContentChange = (newContent: string) => {
    setContent(newContent);
    if (!firstChangeConsumed) {
      firstChangeConsumed = true;
      return;
    }
    markDirtyAndScheduleSave();
  };

  // --- Send ---

  const sendRequirements: {
    error: ComposeValidationError;
    met: () => boolean;
  }[] = [
    {
      error: {
        type: 'no_recipient',
        message: 'Please select at least one recipient',
      },
      met: () => form.recipients().to.length > 0,
    },
    {
      error: { type: 'no_message', message: 'Please enter a message' },
      met: () => !!content().trim(),
    },
    {
      error: { type: 'no_subject', message: 'Please enter a subject' },
      met: () => !!form.subject()?.trim(),
    },
    {
      error: {
        type: 'no_link',
        message: 'Unable to find linked email account. Select a sending inbox.',
      },
      met: () => !!link(),
    },
  ];
  const [refusedRequirement, setRefusedRequirement] =
    createSignal<(typeof sendRequirements)[number]>();

  // Snapshot the form so an undo can reopen it as it was.
  const rememberForUndo = (draftId: string, inboxId: string) => {
    const currentEditor = editor();
    if (!currentEditor) return;
    composeUndo.remember({
      senderEmail: form.senderEmail() ?? link()?.email_address,
      inboxId,
      draftId,
      threadId: currentThreadId(),
      recipients: structuredClone(unwrap(form.recipients())),
      subject: form.subject(),
      bodyHtml: currentEditor.read(() => $generateHtmlFromNodes(currentEditor)),
      attachments: [...form.attachments.list()],
      includeSignature: includeSignature(),
    });
  };

  // Everything that follows a successful unschedule: scrub the new thread's
  // cache, restore the server-side draft, and remount the compose view so it
  // restores the form from the undo snapshot.
  const restoreAfterUndoSend = async (
    draftId: string,
    threadId: string | undefined,
    inboxId: string | undefined,
    draftRestored = false
  ) => {
    const snapshot = composeUndo.peek(draftId);
    if (!draftRestored)
      await props.drafts.restoreDraft({
        draftId,
        threadId,
        draft: snapshot
          ? {
              bcc: snapshot.recipients.bcc.map(
                convertEmailRecipientToContactInfo
              ),
              cc: snapshot.recipients.cc.map(
                convertEmailRecipientToContactInfo
              ),
              db_id: draftId,
              subject: snapshot.subject,
              sender_email: snapshot.senderEmail,
              to: snapshot.recipients.to.map(
                convertEmailRecipientToContactInfo
              ),
            }
          : undefined,
        html: snapshot?.bodyHtml,
        inboxId,
      });

    if (snapshot) composeUndo.reopen(draftId, snapshot);
    props.host?.showDraft?.(draftId);
  };

  let stopWatchingSend: (() => void) | undefined;
  let disposed = false;
  const stopFollowingSend = () => {
    stopWatchingSend?.();
    stopWatchingSend = undefined;
  };
  onCleanup(() => {
    disposed = true;
    stopFollowingSend();
  });
  // A send that settles after its composer closed leaves the user where they went.
  const showSentThread = (threadId: string) => {
    if (disposed) return;
    try {
      props.host?.showThread?.(threadId);
    } catch (error) {
      props.notices.reportError(error);
    }
  };
  // A thread minted with a new draft has no server row to open until the
  // server accepts the send and names it.
  const followSentThread = (send: QueuedSend) => {
    stopFollowingSend();
    if (disposed) return;
    stopWatchingSend = props.delivery.watchSentThread?.(send, (threadId) => {
      stopWatchingSend = undefined;
      showSentThread(threadId);
    });
  };

  // Undo retains the inbox used by the send even after navigation.
  const undoSend = async (
    draftId: string,
    threadId: string | undefined,
    inboxId: string | undefined,
    send?: QueuedSend
  ) => {
    // The thread waits while Undo runs; a send Undo could not stop still opens it.
    const following = stopWatchingSend !== undefined;
    stopFollowingSend();
    let undone = false;
    try {
      await props.delivery.undoSend({
        sendAttemptId: send?.sendAttemptId,
        threadId,
        draftId,
        inboxId,
        onUndone: (result) => {
          undone = true;
          return restoreAfterUndoSend(
            draftId,
            threadId,
            inboxId,
            result?.draftRestored
          );
        },
      });
    } finally {
      if (following && !undone && send) followSentThread(send);
    }
  };

  const afterSend = (
    identity: PersistedEmailIdentity,
    inboxId: string | undefined,
    /** The thread handle the server had not confirmed when Send was pressed. */
    unconfirmedThreadId: string | undefined
  ) => {
    const draftId = identity.draftId;
    const threadId = identity.threadId;
    const send = identity.sendAttemptId
      ? { sendAttemptId: identity.sendAttemptId, inboxId: identity.inboxId }
      : undefined;
    // The outbox delivers an online send right away; offline it waits on this device.
    const offline = props.connectivity.looksOffline();
    if (draftId) endUndoSend(draftId);
    announceQueuedSend({
      notices: props.notices,
      delivery: props.delivery,
      sendAttemptId: identity.sendAttemptId,
      queuedOffline: offline,
      undo: draftId
        ? () => {
            void undoSend(draftId, threadId ?? undefined, inboxId, send).catch(
              props.notices.reportError
            );
          }
        : undefined,
    });
    // The server has no thread to show until an offline send goes out.
    if (offline) {
      try {
        props.host?.goBack?.();
      } catch (error) {
        props.notices.reportError(error);
      }
    } else if (
      threadId &&
      (identity.persistence !== 'queued' || threadId !== unconfirmedThreadId)
    )
      showSentThread(threadId);
    else if (send) followSentThread(send);
  };

  const onSubmit = async () => {
    if (deliveryBlocked()) return;
    if (
      restoring() ||
      attachmentPersistence.removing() ||
      schedule.pending() ||
      submitting() ||
      discarding() ||
      movingInbox() ||
      draftTransfer?.pending() ||
      completed() ||
      terminalState() ||
      sendLocked() ||
      // The composer is settling a draft the server says was sent.
      session.alreadySent()
    )
      return;
    const refused = sendRequirements.find((requirement) => !requirement.met());
    setRefusedRequirement(refused);
    const currentEditor = editor();
    const currentLink = link();
    const recipients = form.recipients();
    if (refused || !currentLink) return;
    // A send commits to the displayed sender, including an implicit primary.
    // Keep that choice if its inbox disappears while the draft is being saved.
    if (form.selectedInboxId() === undefined)
      form.setSelectedInbox(currentLink.id, form.senderEmail());

    const offline = sendRefusalBeforeSave(
      props.connectivity,
      props.delivery.queueActive?.(activeInboxId()),
      form.attachments
        .list()
        .some(
          (attachment) => attachment.type === 'local' && !attachment.uploaded
        )
    );
    if (offline) return refuseSend(props.notices, offline);
    if (pendingInlineMedia(editor()))
      return refuseSend(props.notices, 'media-not-uploaded');
    if (attachmentLinks.uploading())
      return refuseSend(props.notices, 'files-uploading');
    // Send Later schedules the saved draft; only immediate sends use the outbox.
    const scheduleAction = schedule.action();
    if (scheduleAction === 'unavailable') {
      props.notices.feedback.alert(
        `This email is scheduled for ${schedule.confirmedTime()?.toLocaleString()}. Choose a new time to update it, or cancel the schedule to edit.`
      );
      return;
    }
    if (scheduleAction === 'schedule' || scheduleAction === 'update') {
      const result = await schedule.submit();
      // Another composer may have cancelled the schedule while it committed.
      if (result === 'scheduled' && schedule.state().type === 'scheduled') {
        const scheduledDraftId = currentDraftId();
        if (scheduledDraftId) rememberForUndo(scheduledDraftId, currentLink.id);
        setCompleted(true);
        const threadId = currentThreadId();
        if (threadId) showSentThread(threadId);
      }
      return;
    }

    setSendPhase('preparing');
    const sendOperation = ++sendOperationVersion;
    const sendGeneration = identityVersion;
    // Send to the composer's sent state; an early return cancels it.
    const sendUi = startUiOperation('email.send', {
      attributes: {
        'email.send.queued':
          props.delivery.queueActive?.(activeInboxId()) ?? false,
      },
    });
    let sent = false;
    // Accepted sends move the composer to a new identity, yet what fails
    // after that still needs reporting.
    let accepted = false;
    try {
      // Durable sends need the latest local copy, without waiting for a server save.
      const epochBeforeSave = session.epoch();
      if (
        props.delivery.queueActive?.(activeInboxId()) &&
        props.drafts.saveLocalDraft &&
        form.attachments
          .list()
          .every((attachment) =>
            attachment.type === 'local'
              ? attachment.uploaded
              : attachment.type === 'remote'
                ? !attachment.uploadPending
                : true
          ) &&
        (form.attachments.list().length === 0 || session.serverConfirmed())
      ) {
        await autosave.saveLocal();
      } else {
        try {
          await autosave.save();
        } catch (error) {
          // Legacy standalone sends can proceed without a saved draft. A
          // durable send pins the local copy it saved, so a failed local write
          // would leave Undo an older one; a failed server save alone does not.
          if (
            props.delivery.queueActive?.(activeInboxId()) &&
            autosave.localSaveState() === 'failed'
          ) {
            props.notices.reportError(error);
            return refuseSend(props.notices, 'draft-not-saved');
          }
        }
      }
      // Already sent from another device: the composer was reset mid-save.
      if (session.isStale(epochBeforeSave)) return;
      // An inbox can leave the usable catalog while persistence is pending.
      // Never let a missing sender become the delivery adapter's default inbox.
      if (activeInboxId() !== currentLink.id)
        return refuseSend(props.notices, 'inbox-changed');
      const expectedLocalVersion = props.delivery.queueActive?.(activeInboxId())
        ? persistence.localVersion()
        : undefined;
      const identity = session.identity();
      const refusal = sendRefusalAfterSave({
        identity,
        autosaveAllowed: session.autosaveAllowed(),
        attachments: form.attachments.list(),
        // A failed REST save leaves unused handles; the send can still create the message.
        unqueuedHandleMaySend: true,
        queueActive: props.delivery.queueActive?.(activeInboxId()),
      });
      if (refusal) return refuseSend(props.notices, refusal);

      if (
        sendGeneration !== identityVersion ||
        completed() ||
        terminalState() ||
        schedule.pending() ||
        schedule.action() !== 'send'
      )
        return;

      const draftId = identity.kind === 'server' ? identity.draftId : undefined;
      if (pendingInlineMedia(editor()))
        return refuseSend(props.notices, 'media-not-uploaded');

      // Snapshot editor state so undo-send can restore it
      if (draftId) rememberForUndo(draftId, currentLink.id);

      const prepared = prepareEmailBody(currentEditor);
      if (!prepared) return;

      const bodyMacro = content();

      setSendPhase('sending');
      const result = await props.delivery.sendMessage({
        expectedLocalVersion,
        clientHandles: {
          draftId: currentDraftId()!,
          threadId: currentThreadId(),
        },
        attachmentIds: form.attachments
          .list()
          .filter((a) => a.type === 'local' || a.type === 'remote')
          .flatMap((a) => (a.attachmentId ? [a.attachmentId] : [])),
        forwardedAttachmentIds: form.attachments
          .list()
          .filter((a) => a.type === 'forwarded' || a.type === 'native')
          .flatMap((a) => (a.attachmentId ? [a.attachmentId] : [])),
        message: {
          sender_email: form.senderEmail() ?? currentLink.email_address,
          to: convertToContactInfoArray(recipients.to),
          cc:
            recipients.cc.length > 0
              ? convertToContactInfoArray(recipients.cc)
              : [],
          bcc:
            recipients.bcc.length > 0
              ? convertToContactInfoArray(recipients.bcc)
              : [],
          subject: form.subject(),
          body_text: prepared.bodyText,
          body_html: prepared.bodyHtml,
          body_macro: bodyMacro,
          db_id: draftId,
          // Backend includes the signature by default for new emails; only signal
          // an explicit dismiss. Omitting it falls through to the backend default.
          include_signature: includeSignature() ? undefined : false,
          draft_generation: draftGeneration(),
        },
        inboxId: currentLink.id,
      });

      if (
        sendGeneration !== identityVersion ||
        session.isStale(epochBeforeSave)
      )
        return;
      setSentDraftId(currentDraftId());
      setCompleted(true);
      // A save still queued behind one on the wire holds the sent text:
      // after the reset it would make a new draft of it.
      identityVersion += 1;
      accepted = true;
      autosave.cancel();
      session.dispatch({ type: 'reset' });
      setDraftGeneration(0);
      afterSend(
        result,
        currentLink.id,
        identity.kind === 'handle' ? identity.threadId : undefined
      );
      sent = true;
      sendUi.afterPaint();
    } catch (error) {
      sendUi.finish('error');
      if (sendGeneration !== identityVersion && !accepted) return;
      props.notices.reportError(error);
      if (!completed()) props.notices.feedback.failure('Failed to send email');
    } finally {
      if (!sent) sendUi.cancel();
      if (sendOperation === sendOperationVersion) setSendPhase('idle');
    }
  };

  const scheduling = schedule.pending;
  const scheduleBlocked = () =>
    sendLocked() ||
    restoring() ||
    deliveryBlocked() ||
    attachmentPersistence.removing() ||
    submitting() ||
    discarding() ||
    movingInbox() ||
    !!draftTransfer?.pending() ||
    completed();
  const handleSendTimeChange = (date: Date | null) => {
    if (scheduleBlocked()) return false;
    return schedule.select(date);
  };

  // --- Reset / delete ---

  const resetState = () => {
    setSentDraftId(undefined);
    setRestoredBodyHtml(plainTextToHtml(''));
    attachmentLinks.detach();
    clearEmailBody(editor());
    setContent('');
    session.dispatch({ type: 'reset' });
    setDraftGeneration(0);
    form.clear();
    schedule.reset();
    setTerminalState(undefined);
  };

  const deleteDraftAndReset = async () => {
    if (schedule.state().type === 'scheduled') {
      props.notices.feedback.alert(
        'Cancel the schedule before deleting this draft.'
      );
      return false;
    }
    if (discardBlocked() || scheduling()) return false;
    setDiscarding(true);
    autosave.cancel();
    // A standalone draft owns its thread, so nothing is left to show. Leave
    // first, because a queued save or delete can take minutes and the
    // optimistic delete empties a draft-only thread around this composer.
    // Discarding keeps autosave paused, so disposal cannot save it again.
    // A host that cannot leave must not keep the draft from being deleted.
    try {
      props.host?.goBack?.();
    } catch (error) {
      props.notices.reportError(error);
    }
    try {
      // Recorded before waiting for a save still on its way, which can take
      // the server's round trip: a page closed meanwhile still discards it.
      await autosave.flushLocal().catch(props.notices.reportError);
      const requested = currentDraftId();
      if (requested)
        await props.drafts
          .requestDiscard?.({
            draftId: requested,
            threadId: currentThreadId(),
            expectedLocalVersion: persistence.localVersion(),
            requestedBy: persistence.writer,
          })
          .catch(props.notices.reportError);
      // A first save may still be creating the draft. Delete its returned ID
      // after it settles so discard cannot leave an orphan behind.
      await autosave.settled().catch(() => {});
      await autosave.flushLocal().catch(props.notices.reportError);
      const draftId = currentDraftId();
      if (draftId) {
        try {
          await deleteDraftForDiscard(props.drafts, {
            draftId,
            draftGeneration: draftGeneration(),
            threadId: currentThreadId(),
            inboxId: activeInboxId(),
            expectedLocalVersion: persistence.localVersion(),
            requestedBy: persistence.writer,
          });
        } catch (error) {
          if (error instanceof DraftDiscardChangedElsewhere) {
            props.notices.feedback.alert(error.message);
            return false;
          }
          // The draft went out meanwhile, so nothing is left to discard: the
          // discard drops the text as asked instead of failing.
          if (!session.alreadySent()) {
            await reportPersistenceFailure(error, 'delete');
            setDiscarding(false);
            void lifecycle.refresh().catch(props.notices.reportError);
            throw error;
          }
          props.notices.reportError(error);
        }
      }
      identityVersion += 1;
      resetState();
      return true;
    } finally {
      setDiscarding(false);
    }
  };

  const detachFromObsoleteDraft = (
    reason: KeptAsNewDraftReason,
    unsavedEdits: number,
    message: string
  ) => {
    recordKeptAsNewDraft(reason, { draftId: session.draftId(), unsavedEdits });
    identityVersion += 1;
    autosave.cancel();
    session.dispatch({ type: 'reset' });
    setDraftGeneration(0);
    const omittedAttachments = attachmentPersistence.detach();
    attachmentLinks.detach();
    schedule.detach();
    setCompleted(false);
    setTerminalState(undefined);
    props.notices.feedback.alert(message);
    if (omittedAttachments) {
      props.notices.feedback.alert(
        'Previously saved attachments could not be copied to the new draft. Please attach those files again.'
      );
    }
    void autosave.save().catch(() => {});
  };

  let lastScheduledTime = schedule.confirmedTime()?.toISOString();
  let handledTerminalIdentity: string | undefined;
  let reconcileAfterQueuedSend = false;
  const lifecycleInputs = () =>
    [
      lifecycle.state(),
      scheduling(),
      movingInbox() || !!draftTransfer?.pending(),
      submitting(),
      sendLocked() || restoring(),
    ] as const;
  createEffect(
    on(lifecycleInputs, ([state, , moving, sending, queued]) => {
      if (queued) {
        reconcileAfterQueuedSend = true;
        return;
      }
      if (reconcileAfterQueuedSend) {
        reconcileAfterQueuedSend = false;
        // Admission's non-draft observation predates the cancellation.
        void lifecycle.refresh().catch(props.notices.reportError);
        return;
      }
      // While this composer sends, the draft turning into a sent message is
      // its own doing; the send settles the composer and replays the rest.
      if (
        !state ||
        !session.serverConfirmed() ||
        state.draftId !== currentDraftId() ||
        state.threadId !== currentThreadId() ||
        (state.inboxId !== undefined && state.inboxId !== persistedInboxId()) ||
        moving ||
        sending ||
        discarding()
      )
        return;

      if (state.type === 'scheduled') {
        const unsavedEdits = persistence.unsavedEdits(editVersion);
        if (unsavedEdits > 0) {
          detachFromObsoleteDraft(
            'scheduled-elsewhere',
            unsavedEdits,
            'This email was scheduled in another tab. Your newer text was kept as a new draft.'
          );
          return;
        }
        const nextTime = new Date(state.sendTime);
        const changedElsewhere =
          !schedule.confirmedTime() ||
          schedule.confirmedTime()?.getTime() !== nextTime.getTime();
        schedule.observe(state);
        if (changedElsewhere && lastScheduledTime !== state.sendTime) {
          props.notices.feedback.alert(
            `Email scheduled for ${nextTime.toLocaleString()}. Cancel the schedule to edit.`
          );
        }
        lastScheduledTime = state.sendTime;
        return;
      }

      if (state.type === 'editing') {
        const wasScheduled = schedule.state().type === 'scheduled';
        schedule.observe(state);
        if (wasScheduled && schedule.state().type === 'editing') {
          session.dispatch({ type: 'schedule-cancelled' });
          setCompleted(false);
          lastScheduledTime = undefined;
          props.notices.feedback.success(
            'Schedule cancelled. This email is editable again.'
          );
        }
        return;
      }

      if (handledTerminalIdentity === `${state.draftId}:${state.type}`) return;
      handledTerminalIdentity = `${state.draftId}:${state.type}`;
      settleTerminal(state);
    })
  );

  /**
   * The draft was sent or deleted elsewhere. Edits it lacks are kept as a
   * new draft (true); without any, the composer leaves the draft.
   */
  function settleTerminal(state: SentDraft | { type: 'missing' }): boolean {
    // Only a confirmed schedule makes a delivery "the scheduled email"; any
    // other draft was sent from another tab or device.
    const wasScheduled = schedule.state().type === 'scheduled';
    const unsavedEdits = persistence.unsavedEdits(
      editVersion,
      state.type === 'sent' ? state.sentCopy : undefined
    );
    // Edits that emptied the draft leave nothing to keep. Without its editor
    // the composer cannot tell, and keeps them.
    if (unsavedEdits > 0 && (!editor() || collectDraft())) {
      detachFromObsoleteDraft(
        state.type === 'sent' ? 'sent-elsewhere' : 'changed-elsewhere',
        unsavedEdits,
        state.type !== 'sent'
          ? 'The draft changed elsewhere. Your newer text was kept as a new draft.'
          : wasScheduled
            ? 'The scheduled email was sent while you were editing. Your newer text was kept as a new draft and was not sent.'
            : 'This email was already sent. Your newer text was kept as a new draft and was not sent.'
      );
      return true;
    }

    identityVersion += 1;
    autosave.cancel();
    session.dispatch({ type: 'reset' });
    setDraftGeneration(0);
    schedule.detach();
    setCompleted(true);
    setTerminalState(state.type);
    if (state.type === 'sent') {
      if (wasScheduled) props.notices.feedback.success('Scheduled email sent');
      if (state.threadId) props.host?.showThread?.(state.threadId);
    } else {
      props.notices.feedback.alert('This draft is no longer available.');
      props.host?.goBack?.();
    }
    return false;
  }

  const settleAlreadySent = createAlreadySentSettlement({
    session,
    read: lifecycle.refreshIdentity,
    notices: props.notices,
    superseded: () => disposed || discarding(),
    settle: settleTerminal,
  });
  const settleRemovedCopy = createRemovedCopySettlement({
    session,
    read: lifecycle.refreshIdentity,
    identity: () => identityVersion,
    superseded: () =>
      disposed || discarding() || persistencePaused() || persistence.removing(),
    settle: settleTerminal,
  });

  draftTransfer = createDraftTransfer({
    draftGeneration,
    onTransferred: () => setDraftGeneration(0),
    session,
    persistence,
    drafts: props.drafts,
    attachments: form.attachments,
    save: () => autosave.save(),
    invalidateOldSaves: () => {
      identityVersion += 1;
      autosave.cancel();
    },
  });
  // The move has committed, so a host that cannot show it must not turn the
  // switch into a failed inbox change.
  const showMovedDraft = (moved: { draftId: string; threadId: string }) => {
    try {
      props.host?.showMovedDraft?.(moved);
    } catch (error) {
      props.notices.reportError(error);
    }
  };
  const selectInbox = async (inboxId: string, senderEmail?: string) => {
    const sourceInboxId = activeInboxId();
    // Another address of the same inbox changes only the sender, an edit: it
    // saves like typed text, without locking the composer.
    const sameInbox = inboxId === sourceInboxId;
    if (
      sendLocked() ||
      restoring() ||
      (sameInbox ? operationBlocked() : inboxSwitchBlocked()) ||
      submitting() ||
      discarding() ||
      movingInbox() ||
      completed() ||
      schedule.state().type === 'scheduled' ||
      scheduling() ||
      session.alreadySent()
    )
      return;
    const moveFrom = sameInbox ? undefined : sourceInboxId;
    if (moveFrom) setMovingInbox(true);
    try {
      const destination = props.accounts
        .inboxes()
        .find((inbox) => inbox.id === inboxId);
      if (!destination) return;
      if (!sourceInboxId && currentDraftId()) {
        throw new Error(
          'Reconnect the draft’s original inbox before changing its sender.'
        );
      }
      autosave.cancel();
      const moved = moveFrom
        ? await draftTransfer?.move(destination, moveFrom)
        : undefined;
      form.setSelectedInbox(inboxId, senderEmail);
      editVersion += 1;
      setDraftDirty(true);
      // The save captures the new sender before the host can unmount this
      // composer to show the moved draft.
      const saved = autosave.save();
      if (moved) showMovedDraft(moved);
      await saved;
    } catch (error) {
      // The save reports its own failure, as for typed text; a Retry here
      // could put back this pick after a newer one.
      if (sameInbox) return;
      props.notices.reportError(error);
      props.notices.feedback.failure(
        error instanceof Error
          ? error.message
          : 'Could not change inbox. Retry the same inbox to recover.',
        {
          actions: [
            {
              label: 'Retry inbox change',
              onClick: () => {
                fireAndForget(
                  selectInbox(inboxId, senderEmail),
                  'email-compose'
                );
              },
            },
          ],
        }
      );
    } finally {
      if (moveFrom) setMovingInbox(false);
    }
  };

  // --- Derived state ---

  const initialHtml = () => {
    if (restoredBodyHtml() !== undefined) return restoredBodyHtml();
    if (restoredSnapshot) {
      return restoredSnapshot.bodyHtml;
    }

    const draft = form.draft;
    if (!draft) {
      return !initialDraftId && props.initialBodyText
        ? plainTextToHtml(props.initialBodyText)
        : undefined;
    }

    const html = draftEditorHtml(draft);
    if (html) return html;

    if (draft.body_text) {
      return plainTextToHtml(draft.body_text);
    }
  };

  const getRecipientOptions = () => {
    const fromDraft = props.recipientOptions?.();
    return fromDraft ?? destinationOptions();
  };

  const previewName = createMemo(() => {
    const recipients = form.recipients().to;
    if (recipients.length === 0) {
      return 'Draft email';
    }

    if (recipients.length === 1) {
      let recipientName = recipients[0].data.email;

      if (recipients[0].kind === 'user') {
        recipientName = props.recipientName(recipients[0].data.id);
      }

      return recipientName ? `Email to ${recipientName}` : 'Draft email';
    }

    const names = recipients
      .slice(0, 2)
      .map((r) => {
        if (r.kind === 'user') {
          return props.recipientName(r.data.id);
        }
        return r.data.email || 'Unknown';
      })
      .filter(Boolean);

    if (recipients.length > 2) {
      return `Email to ${names.join(', ')}, and others`;
    }

    return `Email to ${names.join(' and ')}`;
  });

  // --- Context value ---

  const ctxValue: ComposeState = {
    // Form state (read)
    recipients: form.recipients,
    subject: form.subject,
    attachments: form.attachments.list,
    initialHtml,

    // Form state (write)
    setRecipients: (field, value) => {
      if (editingPaused() || scheduling()) return;
      form.setRecipients(field, value);
      markDirtyAndScheduleSave();
    },
    setSubject: (value) => {
      if (editingPaused() || scheduling()) return;
      form.setSubject(value);
      markDirtyAndScheduleSave();
    },
    onContentChange,
    onAddAttachments: handleAddAttachments,
    onRemoveAttachment: handleRemoveAttachment,

    // Editor
    captureEditor: setEditor,
    onEditorInitialized: handleEditorInitialized,

    // Actions
    onSend: () => fireAndForget(onSubmit(), 'email-compose'),
    onDelete: () => {
      deleteDraftAndReset().catch(() => {});
    },
    schedule: {
      state: schedule.state,
      selectedTime: schedule.selectedTime,
      confirmedTime: schedule.confirmedTime,
      actionLabel: schedule.actionLabel,
      operation: schedule.operation,
      onSelect: handleSendTimeChange,
      onCancel: cancelSchedule,
      onCheckStatus: schedule.checkStatus,
      pickerDisabled: () => scheduleBlocked() || schedule.pickerDisabled(),
    },

    // Status
    disabled: () =>
      restoring() ||
      sendLocked() ||
      operationBlocked() ||
      hasInboxError() ||
      submitting() ||
      discarding() ||
      movingInbox() ||
      !!draftTransfer?.pending() ||
      completed() ||
      terminalState() !== undefined ||
      scheduling() ||
      schedule.state().type === 'scheduled',
    deleteDisabled: () =>
      discardBlocked() || hasInboxError() || terminalState() !== undefined,
    primaryActionDisabled: () =>
      sendLocked() ||
      deliveryBlocked() ||
      hasInboxError() ||
      submitting() ||
      discarding() ||
      movingInbox() ||
      !!draftTransfer?.pending() ||
      completed() ||
      terminalState() !== undefined ||
      scheduling() ||
      attachmentLinks.uploading() ||
      schedule.action() === 'unavailable' ||
      session.alreadySent(),
    isSending: () =>
      submitting() || scheduling() || operationSending(currentOperation()),
    hasDraft: () => currentDraftId() != null,
    deliveryState: () =>
      terminalState() ??
      (schedule.state().type === 'scheduled' ? 'scheduled' : 'draft'),
    sendUnavailableReason: () => {
      if (sendLocked())
        return 'Queued to send. Cancel the send before editing.';
      if (terminalState() === 'sent')
        return 'This email has already been sent.';
      if (terminalState() === 'missing')
        return 'This draft is no longer available.';
      if (schedule.operation() === 'committing') return 'Scheduling email…';
      if (schedule.operation() === 'updating') return 'Updating schedule…';
      if (schedule.operation() === 'cancelling') return 'Cancelling schedule…';
      if (submitting() || operationSending(currentOperation()))
        return 'Sending…';
      if (attachmentLinks.uploading()) return 'Uploading files to share…';
      if (schedule.action() === 'unavailable')
        return `Scheduled for ${schedule.confirmedTime()?.toLocaleString()}. Choose a new time to update it, or cancel the schedule to edit.`;
      return undefined;
    },

    // Validation
    validationError: (type) => {
      const refused = refusedRequirement();
      if (refused?.error.type !== type || refused.met()) return undefined;
      return refused.error;
    },

    // Recipients
    recipientOptions: getRecipientOptions,
    focusRecipientsOnMount: !hasInboxError() && !resumesUndoneSend,

    // Display
    fromAddress: () => form.senderEmail() ?? link()?.email_address,
    fromInboxes: () => fromInboxOptions(props.accounts.inboxes()),
    inboxesLoading: props.accounts.loading,
    selectedInboxId: () => link()?.id,
    inboxSwitchBlocked,
    // Persist immediately on a sender switch so the draft moves to the new
    // inbox even without a text edit.
    onSelectInbox: (inboxId, senderEmail) => {
      fireAndForget(selectInbox(inboxId, senderEmail), 'email-compose');
    },
  };
  async function retryDraft() {
    if (persistencePaused()) return;
    // Finish this editor's last write before checking the shared revision.
    await autosave.flushLocal().catch(props.notices.reportError);
    await persistence.retry();
    await autosave.save();
  }

  return {
    currentDraftId,
    currentThreadId,
    operationSource,
    draftId: currentDraftId,
    retryDraft,
    flushLocal: autosave.flushLocal,
    localSaveState: autosave.localSaveState,
    context: ctxValue,
    editor,
    form,
    previewName,
    hasInboxError,
    draftDirty,
    deleteDraftAndReset,
    signature,
    includeSignature,
    setIncludeSignature: (include: boolean) => {
      if (persistencePaused() || scheduling()) return;
      setIncludeSignature(include);
    },
  };
}

function convertToContactInfoArray(
  recipients: EmailRecipient[]
): EmailContact[] {
  return recipients.map((recipient) => ({
    email: recipient.data.email,
    name:
      'name' in recipient.data ? recipient.data.name || undefined : undefined,
  }));
}
