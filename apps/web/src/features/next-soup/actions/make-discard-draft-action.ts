import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { type EmailEntity, type EntityData, isEmailEntity } from '@entity';
import { Telemetry } from '@macro-inc/observability';
import { useDeleteDraftMutation } from '@queries/email/draft';
import { publishDraftLifecycleChange } from '@queries/email/draft-lifecycle-events';
import {
  deleteEmailDraftQueued,
  draftQueueActive,
} from '@queries/email/draft-queue';
import { useNonPrimaryEmailLinkIdHeader } from '@queries/email/link';
import {
  readLocalThreadDrafts,
  readServerThreadDrafts,
  type ThreadDraftHandle,
} from '@queries/email/thread-drafts';
import { err, ok, type Result, ResultAsync } from 'neverthrow';
import { match } from 'ts-pattern';
import type { EntityActionListState } from './entity-action-context';

type DiscardFailure =
  | { kind: 'thread-unavailable'; codes: string[] }
  /** The draft queue already showed its own notice for this rejection. */
  | { kind: 'rejected'; code: string }
  | { kind: 'delete-failed'; error: unknown };

const deleteFailed = (error: unknown): DiscardFailure => ({
  kind: 'delete-failed',
  error,
});

/**
 * Discards the drafts on email thread rows, as the composer's discard
 * shortcut does, without opening them. The thread keeps its row and its
 * place in the list; only the draft badge and preview fall back to the
 * thread's latest message.
 */
export const makeDiscardDraftAction = () => {
  const remove = useDeleteDraftMutation();
  const toHeaderLinkId = useNonPrimaryEmailLinkIdHeader();

  // A scheduled draft is a pending send, which must be unscheduled before
  // it can be discarded; its thread's drafts leave it out.
  const canExecute = (entity: EntityData): entity is EmailEntity =>
    isEmailEntity(entity) && entity.isDraft && !entity.scheduledSendTime;

  const deleteDraft = async (
    draft: ThreadDraftHandle
  ): Promise<Result<void, DiscardFailure>> => {
    const { threadId } = draft;
    let queued = false;
    if (draftQueueActive()) {
      const outcome = await ResultAsync.fromPromise(
        deleteEmailDraftQueued({
          draftId: draft.draftId,
          draftGeneration: draft.draftGeneration,
          threadId,
        }),
        deleteFailed
      );
      if (outcome.isErr()) return err(outcome.error);
      if (outcome.value.kind === 'rejected')
        return err({ kind: 'rejected', code: outcome.value.code });
      queued = outcome.value.kind === 'queued';
    } else {
      const removed = await ResultAsync.fromPromise(
        remove.mutateAsync({
          draftId: draft.draftId,
          draftGeneration: draft.draftGeneration,
          threadId,
          linkId: toHeaderLinkId(draft.inboxId),
        }),
        deleteFailed
      );
      if (removed.isErr()) return err(removed.error);
    }
    // An open composer on this draft rereads it and closes.
    publishDraftLifecycleChange(draft.draftId, draft.inboxId, { queued });
    return ok(undefined);
  };

  const deleteDrafts = async (
    drafts: readonly ThreadDraftHandle[]
  ): Promise<Result<void, DiscardFailure>> => {
    for (const draft of drafts) {
      const deleted = await deleteDraft(draft);
      if (deleted.isErr()) return deleted;
    }
    return ok(undefined);
  };

  const discardThreadDrafts = (
    thread: EmailEntity
  ): Promise<Result<number, DiscardFailure>> =>
    Telemetry.span('email.draft_discard.list', async (span) => {
      span.setAttr('email.thread_id', thread.id);
      // Working copies on this device are queued while the thread is read,
      // so a page closed during the read still discards them: the next tab
      // replays the queue. The server's drafts need the read for their IDs.
      const local = await readLocalThreadDrafts(thread.id);
      const serverRead = readServerThreadDrafts(thread.id, local);
      const deletedLocal = await deleteDrafts(local.handles);
      const server = await serverRead;
      if (deletedLocal.isErr()) {
        span.error(`Draft discard ${deletedLocal.error.kind}`);
        return err(deletedLocal.error);
      }
      if (server.isErr()) {
        span.error('Thread drafts unavailable');
        return err(server.error);
      }
      const count = local.handles.length + server.value.length;
      span.setAttr('email.draft_discard.count', count);
      const deletedServer = await deleteDrafts(server.value);
      if (deletedServer.isErr()) {
        span.error(`Draft discard ${deletedServer.error.kind}`);
        return err(deletedServer.error);
      }
      return ok(count);
    });

  const reportFailure = (failure: DiscardFailure) =>
    match(failure)
      .with({ kind: 'thread-unavailable' }, ({ codes }) =>
        Telemetry.error(
          new Error(`Thread drafts unavailable: ${codes.join(', ')}`)
        )
      )
      .with({ kind: 'rejected' }, () => undefined)
      .with({ kind: 'delete-failed' }, ({ error }) => Telemetry.error(error))
      .exhaustive();

  const execute = async (entities: EntityData[]) => {
    const threads = entities.filter(canExecute);
    if (threads.length === 0) return;

    const results = await Promise.all(threads.map(discardThreadDrafts));
    const failures = results.flatMap((result) =>
      result.isErr() ? [result.error] : []
    );
    if (failures.length > 0) {
      failures.forEach(reportFailure);
      if (failures.some((failure) => failure.kind !== 'rejected'))
        toast.failure(t('entityActions.toastDiscardDraftFailed'));
      return;
    }
    const discarded = results.reduce(
      (sum, result) => sum + (result.isOk() ? result.value : 0),
      0
    );
    if (discarded === 0) return;
    toast.success(
      t('entityActions.toastDiscardedDrafts', { count: discarded }),
      { duration: 3_000, stack: true, hideOnMobile: true }
    );
  };

  /** Rows stay where they are, even though the thread's sort time moves back
   *  to its latest received message. */
  const executeWithSoup = async (
    entities: EntityData[],
    soup: EntityActionListState
  ) => {
    soup.positions?.hold(entities.filter(canExecute).map(({ id }) => id));
    await execute(entities);
  };

  return { canExecute, execute, executeWithSoup };
};
