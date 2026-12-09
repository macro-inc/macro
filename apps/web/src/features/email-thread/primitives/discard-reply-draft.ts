import { t } from '@app/lib/i18n';
import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry } from '@macro-inc/observability';
import { ResultAsync } from 'neverthrow';
import type {
  EmailComposeFeedback,
  EmailDraftStorage,
} from '../../email-compose/context/compose-capabilities';
import { deleteDraftForDiscard } from '../../email-compose/primitives/draft-persistence';
import type { EmailMessage } from '../../email-message/core/email-message';

export interface DiscardReplyDraftDeps {
  drafts: Pick<EmailDraftStorage, 'deleteDraft'>;
  notices: Pick<EmailComposeFeedback, 'feedback' | 'reportError'>;
  /** The thread stops showing the reply draft to `messageId`. */
  forget(messageId: string): void;
  /** Reads the thread again, so a retry sees the draft as it now is. */
  refresh(): Promise<void>;
}

/**
 * Deletes a saved reply draft without opening its composer, as the
 * composer's trash does: the compose storage's delete, so the draft queue
 * and every cached list update as for any discard, then the thread forgets
 * the draft. Like the composer's, it neither asks first nor offers undo. A
 * scheduled draft is a pending send and stays until its schedule is
 * cancelled. A failed delete keeps the draft, says so, and reads the thread
 * again: the draft may have changed since the thread was read. Resolves
 * whether the draft was deleted.
 */
export async function discardReplyDraft(
  deps: DiscardReplyDraftDeps,
  messageId: string,
  draft: Pick<
    EmailMessage,
    | 'db_id'
    | 'draft_generation'
    | 'thread_db_id'
    | 'link_id'
    | 'scheduled_send_time'
  >
): Promise<boolean> {
  const draftId = draft.db_id;
  if (!draftId) return false;
  if (draft.scheduled_send_time) {
    deps.notices.feedback.alert(t('emailThread.deleteDraftScheduled'));
    return false;
  }
  return await Telemetry.span('email.draft_discard.card', async (span) => {
    span.setAttr('email.thread_id', draft.thread_db_id);
    span.setAttr('email.draft_id', draftId);
    const deleted = await ResultAsync.fromPromise(
      deleteDraftForDiscard(deps.drafts, {
        draftId,
        draftGeneration: draft.draft_generation,
        threadId: draft.thread_db_id,
        inboxId: draft.link_id,
      }),
      (error) => error
    );
    if (deleted.isErr()) {
      span.error('Draft discard failed');
      deps.notices.reportError(deleted.error);
      deps.notices.feedback.failure(t('emailThread.deleteDraftFailed'));
      fireAndForget(deps.refresh(), 'email-thread.discard-reply-draft');
      return false;
    }
    deps.forget(messageId);
    return true;
  });
}
