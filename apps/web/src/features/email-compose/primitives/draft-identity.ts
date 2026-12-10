import { fireAndForget } from '@core/util/fireAndForget';
import { createEffect, createMemo, on, onCleanup } from 'solid-js';
import type {
  EmailComposeFeedback,
  EmailDraftStorage,
} from '../context/compose-capabilities';
import type { LocalDraft } from '../core/local-draft';
import type { DraftSession } from './draft-session';

type DraftIdentityOptions = {
  storage: EmailDraftStorage;
  session: DraftSession;
  notices: Pick<EmailComposeFeedback, 'feedback' | 'reportError'>;
  /** Keeps the editor's text as a new draft after a rejected queued save. */
  recover(): void;
  onAlreadySent(): void;
  /** The server confirmed the draft; false lets the next read hand off again. */
  onConfirmed?(): Promise<boolean | void>;
  /** The server holds the working copy. Runs before the session confirms. */
  onAcknowledged?(local: LocalDraft): void;
  /** Each current read of the working copy, which another tab may have written. */
  onWorkingCopy?(local: LocalDraft): void;
};

/** Refresh identity only: a cache settlement must never reseed a dirty editor. */
export function observeDraftIdentity(options: DraftIdentityOptions) {
  createEffect(
    on(
      () => [options.storage.readDraft, options.storage.watchDrafts] as const,
      ([read, watch]) => {
        if (read && watch) observeAvailableDraftIdentity(options, read, watch);
      }
    )
  );
}

function observeAvailableDraftIdentity(
  {
    storage,
    session,
    notices,
    recover,
    onAlreadySent,
    onConfirmed,
    onAcknowledged,
    onWorkingCopy,
  }: DraftIdentityOptions,
  read: NonNullable<EmailDraftStorage['readDraft']>,
  watch: NonNullable<EmailDraftStorage['watchDrafts']>
) {
  const durableRecovery = !!storage.retryDraft;
  let generation = 0;
  let mutationUuid: string | undefined;
  let disposed = false;
  let uploadHandoff: string | undefined;
  let rejectionNotice: number | undefined;
  const dismissRejectionNotice = () => {
    if (rejectionNotice === undefined) return;
    notices.feedback.dismiss(rejectionNotice);
    rejectionNotice = undefined;
  };
  const reportWorkingCopy = (local: LocalDraft | undefined) => {
    if (local) onWorkingCopy?.(local);
  };
  let lastRefresh: Promise<void> = Promise.resolve();
  const refresh = () => (lastRefresh = readIdentity());
  const readIdentity = async () => {
    const draftId = session.draftId();
    if (!draftId) return;
    const epoch = session.epoch();
    const request = ++generation;
    try {
      const result = await read(draftId, { attachments: false });
      if (
        !result ||
        disposed ||
        request !== generation ||
        session.isStale(epoch) ||
        session.draftId() !== draftId
      )
        return;
      mutationUuid = result.mutationUuid ?? mutationUuid;
      if (
        result.local &&
        ['failed', 'unconfirmed', 'delete-failed'].includes(result.local.status)
      ) {
        session.dispatch({ type: 'rejected', epoch, code: 'INTERNAL' });
      }
      reportWorkingCopy(result.local);
      if (!result.draft) return;
      const current = session.identity();
      const confirmed = result.persistence === 'committed';
      // Count the edits before confirming: confirmation lets delivery
      // observers act, and they compare edits.
      if (confirmed && result.local) onAcknowledged?.(result.local);
      const handoff = async () => {
        const version = `${result.draft!.db_id}:${result.local?.generation ?? ''}:${result.local?.acknowledgedRevision ?? result.draft!.updated_at}`;
        if (version === uploadHandoff) return;
        uploadHandoff = version;
        if ((await onConfirmed?.()) === false && uploadHandoff === version)
          uploadHandoff = undefined;
      };
      if (
        current.kind !== 'none' &&
        current.draftId === result.draft.db_id &&
        current.threadId === result.draft.thread_db_id &&
        current.queued === (result.persistence === 'queued') &&
        (result.persistence === 'queued' ||
          current.inboxId === result.draft.link_id)
      ) {
        if (confirmed) await handoff();
        return;
      }
      session.dispatch({
        type: 'saved',
        epoch,
        identity: {
          draftId: result.draft.db_id,
          threadId: result.draft.thread_db_id,
          inboxId: result.draft.link_id,
          persistence: result.persistence,
        },
      });
      if (confirmed) await handoff();
    } catch (error) {
      notices.reportError(error);
    }
  };
  const rejected = async (settlement: { mutationUuid?: string }) => {
    // An adopted draft coalesces under its original handle, which only the
    // first read reveals; a failure racing that read must wait for it.
    const epoch = session.epoch();
    while (mutationUuid === undefined) {
      const pending = lastRefresh;
      await pending;
      if (disposed || session.isStale(epoch)) return false;
      // A cache notification can replace an in-flight read. Its discarded
      // result cannot identify this draft, so wait for the replacement too.
      if (pending === lastRefresh) break;
    }
    if (disposed || session.isStale(epoch)) return false;
    return settlement.mutationUuid === (mutationUuid ?? session.draftId());
  };
  const unsubscribe = watch((settlement) => {
    const epoch = session.epoch();
    fireAndForget(
      (async () => {
        if (
          settlement?.failed &&
          settlement.mutationUuid &&
          (await rejected(settlement))
        ) {
          if (disposed || session.isStale(epoch) || !session.draftId()) return;
          const code = settlement.code ?? 'INTERNAL';
          // The composer is already settling a refusal of this draft.
          if (session.alreadySent()) return;
          if (code !== 'DRAFT_ALREADY_SENT' && !session.autosaveAllowed())
            return;
          session.dispatch({ type: 'rejected', epoch, code });
          if (code === 'DRAFT_ALREADY_SENT') {
            dismissRejectionNotice();
            onAlreadySent();
            return;
          }
          notices.reportError(
            new Error('The server rejected the queued draft save')
          );
          // Durable drafts expose recovery beside the composer actions.
          if (durableRecovery) return;
          rejectionNotice = notices.feedback.failure(
            'Draft could not be saved',
            {
              subtext:
                'Your edits are still in this editor. Save them as a new draft before closing.',
              persistent: true,
              actions: [
                {
                  label: 'Save as new draft',
                  kind: 'save',
                  onClick: () => {
                    if (
                      disposed ||
                      session.isStale(epoch) ||
                      session.autosaveAllowed()
                    )
                      return;
                    recover();
                  },
                },
              ],
            }
          );
          return;
        }
        if (disposed || session.isStale(epoch)) return;
        await refresh();
      })(),
      'email-compose'
    );
  });
  // Session accessors read the whole state signal. Compare their values so
  // unrelated updates do not dismiss rejection notices or reread storage.
  const epoch = createMemo(session.epoch);
  const draftId = createMemo(session.draftId);

  createEffect(
    on(epoch, () => {
      mutationUuid = undefined;
      uploadHandoff = undefined;
      dismissRejectionNotice();
    })
  );
  createEffect(
    on(draftId, () => {
      fireAndForget(refresh(), 'email-compose');
    })
  );
  const reconnect = () => {
    uploadHandoff = undefined;
    fireAndForget(refresh(), 'email-compose');
  };
  window.addEventListener('online', reconnect);
  onCleanup(() => {
    window.removeEventListener('online', reconnect);
    disposed = true;
    dismissRejectionNotice();
    unsubscribe();
  });
}
