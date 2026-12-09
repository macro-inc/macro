import { toast } from '@core/component/Toast/Toast';
import { type Span, Telemetry } from '@macro-inc/observability';
import { queryClient } from '@queries/client';
import { saveEmailComposeDraft } from '@queries/email/graphql/compose';
import { unscheduleEmailMessage } from '@queries/email/integration';
import { emailKeys } from '@queries/email/keys';
import {
  cancelEmailSendAndConfirm,
  EmailSendCancellationPending,
  EmailSendCancellationTooLate,
  EmailSendDeliveryUnconfirmed,
  EmailSendDraftNotRestored,
  readEmailSendIntents,
} from '@queries/email/send-queue';
import type { EmailDraft } from './core/email-draft';
import { prepareEmailBodyFromHtml } from './primitives/prepare-email-body';
import { endUndoSend, tryBeginUndoSend } from './primitives/undo-send-claim';

/**
 * Guards undo-send against duplicate invocations. The undo toast stays
 * clickable during its dismiss animation, so a double-click fires undoSend
 * twice; the second unschedule 404s (the scheduled row is already gone) and
 * flashes a false "Failed to undo send".
 *
 * An id stays claimed after a successful undo so late clicks stay inert; a
 * failed undo releases it (retry allowed), and a new send of the same draft
 * releases it to open the next undo cycle.
 */
/**
 * Unschedule with one retry on transient failures (network errors, 5xx from a
 * redeploy or proxy blip). Retrying is safe: the endpoint treats an
 * already-undone send as success. 400 (already sent — the undo window passed)
 * and 404 (not found) are definitive and not retried.
 */
async function unscheduleWithRetry(
  draftId: string,
  linkId: string | undefined
) {
  const first = await unscheduleEmailMessage({ draftID: draftId }, linkId);
  if (first.isOk()) return first;
  const definitive = first.error.some(
    (e) =>
      e.code === 'NOT_FOUND' ||
      (e.code === 'HTTP_ERROR' && e.message.includes('status: 400'))
  );
  if (definitive) return first;
  await new Promise((resolve) => setTimeout(resolve, 500));
  return unscheduleEmailMessage({ draftID: draftId }, linkId);
}

/** What was thrown, by kind only: a thrown value can carry message content. */
function thrownKind(value: unknown): string {
  if (value instanceof Error) return value.name;
  if (value === null) return 'null';
  if (typeof value === 'object') return value.constructor?.name ?? 'object';
  return typeof value;
}

type UndoStep = 'read' | 'cancel' | 'restore' | 'reopen';

/** Logs an Undo failure with the step it came from and what was thrown. */
function reportUndoFailure(error: unknown, step: UndoStep, span?: Span) {
  const thrown = thrownKind(error);
  span?.setAttr('email_send.undo.step', step);
  span?.setAttr('email_send.undo.thrown', thrown);
  const reported =
    error instanceof Error
      ? error
      : new Error(`Undo send failed at ${step}: ${thrown} thrown`);
  Telemetry.error(reported, {
    'email_send.undo.step': step,
    'email_send.undo.thrown': thrown,
  });
  return reported;
}

/**
 * Once the send is cancelled, Undo has done what was asked: a draft this
 * device could not put back in its composer is still the server's draft.
 */
function announceCancelledWithoutDraft(
  error: unknown,
  step: UndoStep,
  span?: Span
) {
  span?.setAttr('email_send.undo.outcome', 'cancelled_draft_not_reopened');
  reportUndoFailure(error, step, span);
  toast.success('Send cancelled', { subtext: 'Your draft is in Drafts' });
}

/** Durable undo survives navigation and restores only confirmed cancellations. */
export async function runQueuedUndoSend(options: {
  draftId: string;
  attemptId: string;
  onUndone: () => Promise<void> | void;
}): Promise<void> {
  const { draftId, attemptId } = options;
  if (!tryBeginUndoSend(draftId)) return;
  await Telemetry.span('email.send.undo', async (span) => {
    span.setAttr('email_send.attempt_id', attemptId);
    let step: UndoStep = 'read';
    try {
      const intent = (await readEmailSendIntents()).find(
        (row) => row.uuid === attemptId
      );
      if (!intent) throw new Error('This send is no longer available to undo');
      span.setAttr(
        'email_send.link_id',
        intent.metadata.payload.input.attempt.linkId
      );
      step = 'cancel';
      // A submitted send waits for the server to confirm the cancellation,
      // which online takes a moment; only then is the draft restored.
      await toast.promise(cancelEmailSendAndConfirm(intent), {
        loading: 'Cancelling send…',
      });
      step = 'reopen';
      await options.onUndone();
      span.setAttr('email_send.undo.outcome', 'cancelled');
      toast.success('Send cancelled');
    } catch (error) {
      if (error instanceof EmailSendDraftNotRestored) step = 'restore';
      // The claim stays: this send is cancelled, so a late click has nothing to undo.
      if (step === 'restore' || step === 'reopen') {
        announceCancelledWithoutDraft(error, step, span);
        return;
      }
      endUndoSend(draftId);
      if (error instanceof EmailSendCancellationPending) {
        span.setAttr('email_send.undo.outcome', 'pending');
        toast.alert('Cancellation pending', {
          subtext: 'Waiting for confirmation',
        });
        return;
      }
      span.error(reportUndoFailure(error, step, span));
      if (error instanceof EmailSendCancellationTooLate) {
        span.setAttr('email_send.undo.outcome', 'too_late');
        toast.failure('Too late to undo', {
          subtext: 'Delivery has already started',
        });
      } else {
        const unconfirmed = error instanceof EmailSendDeliveryUnconfirmed;
        span.setAttr(
          'email_send.undo.outcome',
          unconfirmed ? 'unconfirmed' : 'failed'
        );
        toast.failure(
          error instanceof EmailSendDeliveryUnconfirmed
            ? error.message
            : 'Failed to undo send'
        );
      }
    }
  });
}

/** Unschedules legacy sends, then restores the composing surface with feedback. */
export async function runUndoSend(options: {
  draftId: string;
  /** The X-Email-Link-Id header value the send itself used. */
  linkId: string | undefined;
  onUndone: () => Promise<void> | void;
}): Promise<void> {
  const { draftId, linkId } = options;
  if (!tryBeginUndoSend(draftId)) return;
  let cancelled = false;
  try {
    const result = await unscheduleWithRetry(draftId, linkId);
    // A non-2xx response comes back as an Err Result (it doesn't throw), so
    // bail before reverting the send appearance in the UI.
    if (result.isErr()) {
      endUndoSend(draftId);
      Telemetry.error(
        new Error(
          `Failed to undo send for draft ${draftId}: ${result.error
            .map((e) => `${e.code}: ${e.message}`)
            .join(', ')}`
        )
      );
      // 400 is the backend's "already sent" — the undo window has passed.
      const alreadySent = result.error.some(
        (e) => e.code === 'HTTP_ERROR' && e.message.includes('status: 400')
      );
      if (alreadySent) {
        toast.failure('Too late to undo', {
          subtext: 'The email was already sent',
        });
      } else {
        toast.failure('Failed to undo send');
      }
      return;
    }
    cancelled = true;
    queryClient.invalidateQueries({
      queryKey: emailKeys.previews._def,
    });

    await options.onUndone();

    toast.success('Send cancelled');
  } catch (e) {
    if (cancelled) {
      announceCancelledWithoutDraft(e, 'reopen');
      return;
    }
    endUndoSend(draftId);
    Telemetry.error(
      e instanceof Error
        ? e
        : new Error(`Failed to undo send for draft ${draftId}`)
    );
    toast.failure('Failed to undo send');
  }
}

/**
 * Overwrites the server-side draft with the pre-send content — the
 * unscheduled message still carries the sent body (appended reply chain
 * and injected signature baked in). A failure is non-fatal: the
 * composer restores from its snapshot either way, and the next draft
 * autosave overwrites the stale body.
 */
export async function restoreDraftBodyAfterUndo(
  draft: Omit<EmailDraft, 'body_html'>,
  bodyHtml: string,
  linkId: string | undefined
): Promise<void> {
  const prepared = prepareEmailBodyFromHtml(bodyHtml);
  try {
    await saveEmailComposeDraft({
      draft: { ...draft, body_html: prepared.bodyHtml },
      inboxId: linkId,
    });
  } catch (error) {
    Telemetry.error(
      error instanceof Error
        ? error
        : new Error('Failed to restore draft body after undo-send')
    );
  }
}
