import { readEmailSendStatus } from '@service-storage/email-send';
import type { SendEmailAttemptInput } from '@service-storage/graphql/generated/graphql';
import { v7 as uuidV7 } from 'uuid';
import { publishDraftRestoration } from './draft-lifecycle-events';
import type { GraphqlSaveEmailDraftArgs } from './graphql/draft';
import {
  emailStorageSession,
  localDraftStore,
  persistLocalEmailSend,
  readLocalDraft,
  readLocalEmailSends,
  readRemovedEmailSendCopy,
  removeLocalEmailSend,
  watchLocalEmailSends,
} from './local-drafts';
import {
  captureSendWorkingCopy,
  retireSendWorkingCopy,
  type SendWorkingCopy,
} from './send-draft-lifecycle';
import {
  emailSendFailureKind,
  recordEmailSend,
  traceEmailSend,
  trackEmailMessageSent,
} from './send-telemetry';

export type { EmailSendIntent } from './send-intent';
export { emailSendMatchesDraft, settledSendAttempt } from './send-intent';

import {
  type EmailSendIntent,
  emailSendMatchesDraft,
  settledSendAttempt,
  usableEmailSendIntents,
} from './send-intent';

/** A pending cancellation never unlocks an attempted send without confirmation. */
export function emailSendLocked(intent: EmailSendIntent): boolean {
  if (intent.locallyCancelled && !intent.metadata.requiresServerConfirmation)
    return false;
  return settledSendAttempt(intent)?.status !== 'CANCELLED';
}

/** A send the outbox lists: approved, not failed and not scheduled. */
export function emailSendListed(intent: EmailSendIntent): boolean {
  const status = settledSendAttempt(intent)?.status;
  return (
    emailSendLocked(intent) &&
    intent.phase !== 'failed' &&
    status !== 'FAILED' &&
    !intent.metadata.payload.input.message.sendTime
  );
}

export async function readEmailSendIntents(): Promise<EmailSendIntent[]> {
  const rows = await readLocalEmailSends();
  return usableEmailSendIntents(rows);
}

/**
 * The working-copy version a send from this browser carried for a draft, or
 * undefined when no send here took it (it was sent from another device). The
 * live intent is read first: removal records its copy before deleting it.
 */
export async function readSentWorkingCopy(
  draftId: string
): Promise<Pick<SendWorkingCopy, 'generation' | 'revision'> | undefined> {
  const intent = (await readEmailSendIntents()).find(
    (row) => emailSendMatchesDraft(row, draftId) && emailSendLocked(row)
  );
  const copy = intent?.metadata.payload.workingCopy;
  if (copy) return { generation: copy.generation, revision: copy.revision };
  return await readRemovedEmailSendCopy(draftId);
}

export const watchEmailSends = watchLocalEmailSends;

export async function sendEmailQueued(args: {
  draft: GraphqlSaveEmailDraftArgs;
  expectedLocalVersion?: Pick<SendWorkingCopy, 'generation' | 'revision'>;
  attachmentIds: string[];
  forwardedAttachmentIds: string[];
  includeSignature?: boolean | null;
  signatureHtml?: string;
  restoreBodyHtml?: string | null;
  restoreBodyText?: string | null;
  restoreBodyMacro?: string | null;
}) {
  args = structuredClone(args);
  const previous = (await readEmailSendIntents()).find(
    (intent) =>
      emailSendMatchesDraft(intent, String(args.draft.draftId)) &&
      emailSendLocked(intent)
  );
  if (previous) throw new Error('This draft is already queued for sending');
  const local = await readLocalDraft(String(args.draft.draftId));
  const draft = {
    ...args.draft,
    draftId: local?.serverDraftId ?? args.draft.draftId,
    threadDbId: local?.serverThreadId ?? args.draft.threadDbId,
  };
  const workingCopy = await captureSendWorkingCopy(
    String(args.draft.draftId),
    args.attachmentIds,
    args.forwardedAttachmentIds,
    args.expectedLocalVersion
  );
  const attemptId = uuidV7();
  const input: SendEmailAttemptInput = {
    attempt: { attemptId, linkId: draft.senderLinkId },
    message: {
      draftId: draft.draftId,
      draftGeneration: draft.draftGeneration ?? 0,
      sendTime: draft.sendTime,
      threadDbId: draft.threadDbId,
      subject: draft.subject,
      linkId: draft.senderLinkId,
      senderEmail: draft.senderEmail,
      replyingToId: draft.replyingToId,
      providerId: draft.providerId,
      providerThreadId: draft.providerThreadId,
      to: draft.to,
      cc: draft.cc,
      bcc: draft.bcc,
      bodyHtml: draft.bodyHtml,
      bodyText: draft.bodyText,
      bodyMacro: draft.bodyMacro,
    },
    attachmentIds: args.attachmentIds,
    forwardedAttachmentIds: args.forwardedAttachmentIds,
    includeSignature: args.includeSignature,
    signatureHtml: args.signatureHtml,
    restoreBodyHtml: args.restoreBodyHtml ?? draft.bodyHtml,
    restoreBodyText: args.restoreBodyText ?? draft.bodyText,
    restoreBodyMacro: args.restoreBodyMacro ?? draft.bodyMacro,
  };
  const intent: EmailSendIntent = {
    uuid: attemptId,
    dispatchVersion: 2,
    phase: 'pending',
    locallyCancelled: false,
    metadata: {
      kind: 'email-send-v1',
      payload: { input, draft, workingCopy },
    },
  };
  await traceEmailSend('persist', input.attempt, () =>
    persistLocalEmailSend(intent, true)
  );
  recordEmailSend({ operation: 'enqueue', outcome: 'queued' }, intent);
  // Every queued send passes here once, whichever surface started it.
  trackEmailMessageSent({ isReply: draft.replyingToId != null });
  return {
    draftId: String(draft.draftId),
    threadId: draft.threadDbId,
    inboxId: draft.senderLinkId,
    sendAttemptId: attemptId,
    persistence: 'queued' as const,
  };
}

/** Cancellation must win before provider submission starts. */
export class EmailSendCancellationTooLate extends Error {
  constructor() {
    super('Delivery already started; cancellation was too late');
    this.name = 'EmailSendCancellationTooLate';
  }
}

export class EmailSendCancellationPending extends Error {
  constructor() {
    super('Cancellation is pending. Check email send status before editing.');
    this.name = 'EmailSendCancellationPending';
  }
}

export class EmailSendDeliveryUnconfirmed extends Error {
  constructor() {
    super(
      'Delivery unconfirmed; check your sent mail. We will not resend automatically.'
    );
    this.name = 'EmailSendDeliveryUnconfirmed';
  }
}

/** The service cancelled the send; only putting its draft back on this device failed. */
export class EmailSendDraftNotRestored extends Error {
  constructor(cause: unknown) {
    super('The send was cancelled, but its draft was not restored here', {
      cause,
    });
    this.name = 'EmailSendDraftNotRestored';
  }
}

/** Returns persisted state independently of any mounted queue observer. */
export async function cancelEmailSendQueued(
  intent: EmailSendIntent
): Promise<EmailSendIntent> {
  const status = settledSendAttempt(intent)?.status;
  if (status === 'DELIVERY_UNCONFIRMED')
    throw new EmailSendDeliveryUnconfirmed();
  if (status === 'SENDING' || status === 'SENT')
    throw new EmailSendCancellationTooLate();
  return await persistLocalEmailSend({
    ...intent,
    cancellationRequested: true,
  });
}

/** Scheduled UI must not become editable merely because Cancel was queued. */
export async function cancelEmailSendAndConfirm(
  intent: EmailSendIntent
): Promise<void> {
  let current = await cancelEmailSendQueued(intent);
  const deadline = Date.now() + 15_000;
  while (true) {
    const status = settledSendAttempt(current)?.status;
    if (
      status === 'CANCELLED' ||
      (current.locallyCancelled && !current.metadata.requiresServerConfirmation)
    ) {
      try {
        await restoreCancelledEmailSend(current);
      } catch (error) {
        throw new EmailSendDraftNotRestored(error);
      }
      return;
    }
    if (status === 'SENT' || status === 'SENDING')
      throw new EmailSendCancellationTooLate();
    if (status === 'DELIVERY_UNCONFIRMED')
      throw new EmailSendDeliveryUnconfirmed();
    if (Date.now() >= deadline) throw new EmailSendCancellationPending();
    await new Promise<void>((resolve) => setTimeout(resolve, 250));
    // The cancellation request is saved and goes out regardless, so a read
    // that fails here says nothing of its outcome: poll again.
    let latest: EmailSendIntent | undefined;
    try {
      latest = (await readEmailSendIntents()).find(
        (row) => row.uuid === intent.uuid
      );
    } catch {
      continue;
    }
    if (latest) {
      current = latest;
      continue;
    }
    const outcome = await settleMissingSend(current);
    if (outcome === 'cancelled') return;
    if (outcome === 'too-late') throw new EmailSendCancellationTooLate();
  }
}

/** What settled a send whose row left the journal, as far as can be told yet. */
async function settleMissingSend(
  intent: EmailSendIntent
): Promise<'cancelled' | 'too-late' | 'unknown'> {
  // Recovery may finish before this poll. Its receipt confirms the same
  // attempt without another request to the service.
  try {
    const session = await emailStorageSession();
    if (await localDraftStore.takeCancellationReceipt(session, intent.uuid))
      return 'cancelled';
  } catch {
    // The service can still confirm when local storage is unavailable.
  }
  // The row can also disappear after delivery or in an older tab.
  let attempt: Awaited<ReturnType<typeof fetchEmailSendStatus>>;
  try {
    attempt = await fetchEmailSendStatus(intent.metadata.payload.input.attempt);
  } catch {
    return 'unknown';
  }
  if (attempt?.status === 'CANCELLED') return 'cancelled';
  if (attempt?.status === 'SENT' || attempt?.status === 'SENDING')
    return 'too-late';
  return 'unknown';
}

/** A status check never resubmits a message. */
export async function fetchEmailSendStatus(
  attempt: SendEmailAttemptInput['attempt']
) {
  return await readEmailSendStatus(attempt, AbortSignal.timeout(15_000));
}

/** Restore the existing draft identity so uploaded and forwarded files stay attached. */
export async function restoreCancelledEmailSend(
  intent: EmailSendIntent
): Promise<void> {
  const started = performance.now();
  try {
    const result = await localDraftStore.restoreSend(
      await emailStorageSession(),
      intent.uuid
    );
    if (!result) return;
    const { draft, intent: restoredIntent } = result;
    publishDraftRestoration({
      draftId: draft.serverDraftId ?? draft.draftId,
      inboxId: draft.inboxId,
      restoration: {
        originalDraftId: String(
          restoredIntent.metadata.payload.input.message.draftId
        ),
        threadId: draft.serverThreadId ?? draft.threadId ?? draft.draftId,
        replyingToId: draft.content.replying_to_id,
        includeSignature: draft.content.include_signature,
      },
    });
    recordEmailSend(
      {
        operation: 'restore',
        outcome: 'completed',
        durationMs: performance.now() - started,
      },
      restoredIntent
    );
  } catch (error) {
    recordEmailSend(
      {
        operation: 'restore',
        outcome: 'error',
        failureKind: emailSendFailureKind(error),
        durationMs: performance.now() - started,
      },
      intent
    );
    throw error;
  }
}

/** Retire a confirmed success without discarding a newer working copy. */
export async function retireEmailSendIntent(
  intent: EmailSendIntent
): Promise<boolean> {
  const current = (await readEmailSendIntents()).find(
    (row) => row.uuid === intent.uuid
  );
  if (!current) return true;
  if (settledSendAttempt(current)?.status !== 'SENT') return false;
  await retireSendWorkingCopy(current.metadata.payload.workingCopy);
  await removeLocalEmailSend(intent.uuid);
  return true;
}

/** Manual reconciliation uses the same attempt; the app-shell runner owns retries. */
export async function recoverEmailSendIntent(
  intent: EmailSendIntent
): Promise<void> {
  await localDraftStore.requestSendCheck(
    await emailStorageSession(),
    intent.uuid
  );
}
