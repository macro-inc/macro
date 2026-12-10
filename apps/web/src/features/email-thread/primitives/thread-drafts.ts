import { type Accessor, createMemo } from 'solid-js';
import { createStore } from 'solid-js/store';
import type { EmailMessage } from '../../email-message/core/email-message';

/**
 * Reconcile server snapshots with newer local knowledge and discarded drafts.
 * `kept` names drafts written for the person after a discard (Draft reply's),
 * which show although their message's earlier draft was discarded.
 * `refused` names drafts whose discard the server refused.
 * `live` lists the ids of each working copy this device holds. Such a draft
 * also shows after a discard unless its copy is the discarded one, under any
 * of its ids: a newer reply, written here or in another tab. A draft only the
 * server knows stays hidden, since it may be the discarded one under an id
 * this view never saw.
 */
export function createThreadDrafts(
  source: Accessor<
    | {
        db_id: string;
        draftMap: Record<string, EmailMessage>;
        filtered: EmailMessage[];
      }
    | undefined
  >,
  kept: Accessor<readonly string[]> = () => [],
  refused: Accessor<readonly string[]> = () => [],
  live: Accessor<readonly (readonly string[])[]> = () => []
) {
  // The newest version of each reply draft seen across query snapshots,
  // keyed by the replied-to message id. A server identity replacing a client
  // handle wins regardless of timestamp: client and server clocks can differ. A cached snapshot populates this the
  // moment it's available (the composer must not wait on the network), and a
  // later fetch upgrades an entry only when its updated_at is newer — so the
  // revalidation of a stale cache wins, but an out-of-order response can't
  // downgrade a draft. Entries missing from a fetch are kept: deletes are
  // handled locally below, and dropping one would collapse an open composer.
  // A draft the snapshot lists as a sent message is gone for good: keeping it
  // would reopen the sent email as an editable draft.
  const serverDrafts = createMemo<
    { threadDbId: string; map: Record<string, EmailMessage> } | undefined
  >((prev) => {
    const data = source();
    if (!data) return undefined;
    const next = data.draftMap;
    if (!prev || prev.threadDbId !== data.db_id) {
      return { threadDbId: data.db_id, map: next };
    }
    const sent = new Set(data.filtered.map((message) => message.db_id));
    const map: Record<string, EmailMessage> = { ...next };
    for (const [messageId, prevDraft] of Object.entries(prev.map)) {
      const nextDraft = map[messageId];
      if (sent.has(prevDraft.db_id)) continue;
      if (
        !nextDraft ||
        (nextDraft.db_id === prevDraft.db_id &&
          new Date(nextDraft.updated_at).getTime() <
            new Date(prevDraft.updated_at).getTime())
      ) {
        map[messageId] = prevDraft;
      }
    }
    return { threadDbId: data.db_id, map };
  });

  // Drafts the user discarded this session. Kept apart from the server map so
  // a fetch that still contains the deleted draft (delete propagation lag)
  // can't resurrect it.
  const [deletedDraftIds, setDeletedDraftIds] = createStore<
    Record<string, number | undefined>
  >({});
  // The drafts themselves, so a kept draft can't bring one of them back.
  const [discardedDraftIds, setDiscardedDraftIds] = createStore<
    Record<string, true | undefined>
  >({});
  const [restoredDrafts, setRestoredDrafts] = createStore<
    Record<
      string,
      { draft: EmailMessage; sourceDraftId: string | undefined } | undefined
    >
  >({});

  // A discard the server refused brings its draft back, here as in Drafts,
  // until the next discard: Keep editing makes it an ordinary draft again.
  // Only a refusal after the discard counts: a draft discarded again while
  // still listed as refused is hidden until it leaves that listing.
  type DiscardPhase = {
    discard: number;
    phase: 'stale' | 'hidden' | 'released';
  };
  const discardPhases = createMemo<Record<string, DiscardPhase>>((previous) => {
    const ids = new Set(refused());
    const next: Record<string, DiscardPhase> = {};
    for (const [messageId, discard] of Object.entries(deletedDraftIds)) {
      if (discard === undefined) continue;
      const current = serverDrafts()?.map[messageId];
      const isRefused = !!current && ids.has(current.db_id);
      const before =
        previous[messageId]?.discard === discard
          ? previous[messageId].phase
          : undefined;
      next[messageId] = {
        discard,
        phase:
          before === 'released' || (before === 'hidden' && isRefused)
            ? 'released'
            : isRefused && before !== 'hidden'
              ? 'stale'
              : 'hidden',
      };
    }
    const messageIds = Object.keys(next);
    return messageIds.length === Object.keys(previous).length &&
      messageIds.every(
        (messageId) =>
          previous[messageId]?.discard === next[messageId].discard &&
          previous[messageId]?.phase === next[messageId].phase
      )
      ? previous
      : next;
  }, {});

  let discards = 0;
  /**
   * `draftId` names the draft discarded. Without it, the message's current
   * one: a draft another tab kept in its place by then would be hidden too.
   */
  const deleteDraftForMessage = (messageId: string, draftId?: string) => {
    const discarded = draftId ?? getDraftForMessage(messageId)?.db_id;
    if (discarded) setDiscardedDraftIds(discarded, true);
    setDeletedDraftIds(messageId, ++discards);
    setRestoredDrafts(messageId, undefined);
  };

  const restoreDraftForMessage = (draft: EmailMessage) => {
    if (!draft.replying_to_id || draft.thread_db_id !== source()?.db_id) return;
    setRestoredDrafts(draft.replying_to_id, {
      draft,
      sourceDraftId: serverDrafts()?.map[draft.replying_to_id]?.db_id,
    });
    setDeletedDraftIds(draft.replying_to_id, undefined);
  };

  const getDraftForMessage = (messageId: string) => {
    const current = serverDrafts()?.map[messageId];
    const discard = deletedDraftIds[messageId];
    const state = discardPhases()[messageId];
    if (
      discard !== undefined &&
      (state?.discard !== discard || state.phase !== 'released')
    ) {
      if (!current || discardedDraftIds[current.db_id]) return undefined;
      const copy = live().find((ids) => ids.includes(current.db_id));
      return kept().includes(current.db_id) ||
        copy?.every((id) => !discardedDraftIds[id])
        ? current
        : undefined;
    }
    const restoration = restoredDrafts[messageId];
    if (!restoration || restoration.draft.thread_db_id !== source()?.db_id)
      return current;
    const restored = restoration.draft;
    // Keep the pre-restoration source behind the explicit snapshot, but adopt a
    // subsequent canonical identity even when the client's clock is ahead.
    return current &&
      (current.db_id !== restoration.sourceDraftId ||
        (current.db_id === restored.db_id &&
          new Date(current.updated_at) >= new Date(restored.updated_at)))
      ? current
      : restored;
  };

  // Drafts derive straight from the query, so "settled" is simply "we have a
  // thread snapshot" — cached or fresh, revalidating or not.
  const initialDraftsSettled = () => serverDrafts() !== undefined;

  return {
    getDraftForMessage,
    deleteDraftForMessage,
    restoreDraftForMessage,
    initialDraftsSettled,
  };
}
