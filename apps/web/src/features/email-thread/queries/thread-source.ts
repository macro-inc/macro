import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { invalidateInvitationScheduling } from '@queries/calendar/invitations';
import { subscribeToDraftLifecycleChanges } from '@queries/email/draft-lifecycle-events';
import { isStructuralThreadError } from '@queries/email/graphql/thread';
import {
  draftDiscardPending,
  isListedLocalDraft,
} from '@queries/email/local-draft-entities';
import { createLocalDraftSource } from '@queries/email/local-draft-source';
import { localDraftMessage } from '@queries/email/local-drafts';
import type { ThreadQueryData, ThreadQueryResult } from '@queries/email/thread';
import type { ApiThread } from '@service-email/generated/schemas';
import {
  type Accessor,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
} from 'solid-js';
import type { LocalDraft } from '../../email-compose/core/local-draft';
import type { EmailThreadSource } from '../context/email-thread-context';
import type { EmailThread } from '../core/email-thread';

/** Project transport data onto feature-owned values; this is not runtime validation. */
export function toEmailThread(thread: ApiThread): EmailThread {
  return {
    access_level: thread.access_level,
    db_id: thread.db_id,
    created_at: thread.created_at,
    updated_at: thread.updated_at,
    inbox_visible: thread.inbox_visible,
    has_received_mail: thread.has_received_mail,
    is_read: thread.is_read,
    latest_inbound_message_ts: thread.latest_inbound_message_ts,
    link_id: thread.link_id,
    messages: thread.messages.map((message) => ({
      calendar_invitations: message.calendar_invitations,
      attachments: message.attachments.map((attachment) => ({
        content_id: attachment.content_id,
        db_id: attachment.db_id,
        filename: attachment.filename,
        mime_type: attachment.mime_type,
        reference_url: attachment.reference_url,
        sfs_id: attachment.sfs_id,
        size_bytes: attachment.size_bytes,
      })),
      attachments_draft: message.attachments_draft.map((attachment) => ({
        content_type: attachment.content_type,
        file_name: attachment.file_name,
        id: attachment.id,
        s3_key: attachment.s3_key,
        upload_pending: attachment.upload_pending,
        content_id: attachment.content_id,
        is_inline: attachment.is_inline,
        size: attachment.size,
      })),
      attachments_forwarded: message.attachments_forwarded.map(
        (attachment) => ({
          attachment_id: attachment.attachment_id,
          filename: attachment.filename,
          mime_type: attachment.mime_type,
          size_bytes: attachment.size_bytes,
        })
      ),
      bcc: message.bcc.map((contact) => ({
        email: contact.email,
        name: contact.name,
        photo_url: contact.photo_url,
      })),
      body_html_sanitized: message.body_html_sanitized,
      body_macro: message.body_macro,
      body_replyless: message.body_replyless,
      body_text: message.body_text,
      cc: message.cc.map((contact) => ({
        email: contact.email,
        name: contact.name,
        photo_url: contact.photo_url,
      })),
      created_at: message.created_at,
      db_id: message.db_id,
      draft_generation: message.draft_generation,
      from: message.from
        ? {
            email: message.from.email,
            name: message.from.name,
            photo_url: message.from.photo_url,
          }
        : message.from,
      internal_date_ts: message.internal_date_ts,
      is_draft: message.is_draft,
      operation: message.operation_status
        ? {
            state: message.operation_status.state,
            revision: message.operation_status.revision,
            remoteVersion: message.operation_status.remote_version,
            issue: message.operation_status.issue,
          }
        : undefined,
      is_read: message.is_read,
      labels: message.labels.map((label) => ({
        name: label.name,
        provider_label_id: label.provider_label_id,
      })),
      link_id: message.link_id,
      provider_id: message.provider_id,
      replying_to_id: message.replying_to_id,
      scheduled_send_time: message.scheduled_send_time,
      scheduled_send_status: message.scheduled_send_status,
      sent_at: message.sent_at,
      snippet: message.snippet,
      subject: message.subject,
      thread_db_id: message.thread_db_id,
      to: message.to.map((contact) => ({
        email: contact.email,
        name: contact.name,
        photo_url: contact.photo_url,
      })),
      updated_at: message.updated_at,
    })),
    project_id: thread.project_id,
    provider_id: thread.provider_id,
  };
}

type DiscardedDraft = {
  copy: string;
  own: boolean;
  forgotten?: { at: EmailThread | undefined };
};

export function createEmailThreadSource(
  threadId: Accessor<string>,
  query: ThreadQueryResult<ThreadQueryData>
): EmailThreadSource & {
  isLocalDraft: Accessor<boolean>;
  refusedDiscards: Accessor<readonly string[]>;
  liveDrafts: Accessor<readonly (readonly string[])[]>;
  discardedDrafts: Accessor<ReadonlySet<string>>;
  localDraftVersion(
    draftId: string
  ): Pick<LocalDraft, 'generation' | 'revision'> | undefined;
} {
  // Status guards prevent a pending Solid resource from suspending its owner.
  const snapshot = createMemo<{
    requested: string;
    generation: string;
    thread?: EmailThread;
  }>((previous) => {
    const requested = threadId();
    const { epoch: generation, paused } = cacheSessionGeneration.state();
    if (paused) return { requested, generation };
    // Structural access/missing errors retire any retained server snapshot so
    // a subsequent same-route pending read never flashes the revoked thread.
    if (query.isError && isStructuralThreadError(query.error)) {
      return { requested, generation };
    }
    if (!query.isSuccess && !query.isError) {
      // Resolving a local handle changes the query key, but must not unmount
      // an open composer while the same thread's canonical page loads.
      return {
        requested,
        generation,
        thread:
          cacheSessionGeneration.isCurrent(previous?.generation) &&
          previous?.requested === requested
            ? previous.thread
            : undefined,
      };
    }
    const data = query.data?.thread;
    if (!data) return { requested, generation };
    // Cache aliases and the async identity lookup have separate subscribers.
    // Keep the last verified row until both observe the canonical identity.
    return {
      requested,
      generation,
      thread:
        data.db_id === requested || data.db_id === query.resolvedThreadId
          ? toEmailThread(data)
          : cacheSessionGeneration.isCurrent(previous?.generation) &&
              previous?.requested === requested
            ? previous.thread
            : undefined,
    };
  });
  // The outbox owns a queued reply, even before its server ID is known.
  const local = createLocalDraftSource(() => true, {
    omitSendLockedReplies: true,
  });
  const discoveringDrafts = () => !local.ready();
  // Server drafts this device's pending discards delete: a copy's own, and
  // for a copy that never learned its server ID, any draft no copy knows that
  // answers its message, since a save on the wire when the discard began still
  // makes one; another device's draft for that message hides with it. A
  // discard that ends with its copy kept releases them. One whose copy is
  // forgotten deleted them, but the delete forgets the copy before its commit
  // drops the draft: a draft still listed then stays hidden until the next
  // snapshot, and one that snapshot drops, or the copy's own draft already
  // dropped, stays hidden, so a later read from a lagging replica can't bring
  // it back.
  const discarded = createMemo<{
    base: EmailThread | undefined;
    tracked: Map<string, DiscardedDraft>;
    gone: Set<string>;
  }>((previous) => {
    const base = snapshot().thread;
    const drafts = local.drafts();
    const copies = new Map(drafts.map((draft) => [draft.key, draft]));
    const known = new Set(
      drafts.flatMap((draft) => [draft.draftId, draft.serverDraftId])
    );
    const listed = new Set(
      (base?.messages ?? [])
        .filter((message) => message.is_draft)
        .map((message) => message.db_id)
    );
    const tracked = new Map<string, DiscardedDraft>();
    const gone = new Set(previous?.gone);
    for (const draft of drafts) {
      if (!draftDiscardPending(draft)) continue;
      for (const id of [draft.draftId, draft.serverDraftId])
        if (id) tracked.set(id, { copy: draft.key, own: true });
      const answering = !draft.serverDraftId && draft.content.replying_to_id;
      if (!answering) continue;
      for (const message of base?.messages ?? [])
        if (
          message.is_draft &&
          message.replying_to_id === answering &&
          !known.has(message.db_id)
        )
          tracked.set(message.db_id, { copy: draft.key, own: false });
    }
    for (const [id, entry] of previous?.tracked ?? []) {
      if (tracked.has(id) || gone.has(id)) continue;
      const copy = copies.get(entry.copy);
      if (copy) {
        if (draftDiscardPending(copy)) tracked.set(id, entry);
        continue;
      }
      if (!entry.forgotten) {
        if (listed.has(id))
          tracked.set(id, { ...entry, forgotten: { at: base } });
        else if (entry.own) gone.add(id);
      } else if (base === entry.forgotten.at) tracked.set(id, entry);
      else if (!listed.has(id) && base?.db_id === entry.forgotten.at?.db_id)
        gone.add(id);
    }
    return { base, tracked, gone };
  });
  // Drafts another tab deleted that no copy here follows. A copy's own
  // discard is in `discarded`, which also lets a refused one show again.
  const [heard, setHeard] = createSignal<readonly string[]>([]);
  onCleanup(
    subscribeToDraftLifecycleChanges((change) => {
      if (change.deleted)
        setHeard((ids) =>
          ids.includes(change.draftId) ? ids : [...ids, change.draftId]
        );
    })
  );
  const discardedDrafts = createMemo<ReadonlySet<string>>(
    () => {
      const { tracked, gone } = discarded();
      const known = new Set(
        local.drafts().flatMap((draft) => [draft.draftId, draft.serverDraftId])
      );
      return new Set([
        ...tracked.keys(),
        ...gone,
        ...heard().filter((id) => !known.has(id)),
      ]);
    },
    new Set(),
    {
      equals: (a, b) => a.size === b.size && [...a].every((id) => b.has(id)),
    }
  );
  const thread = () => {
    const base = snapshot().thread;
    // Establish the recovered draft before a reply editor can latch its seed.
    if (discoveringDrafts()) return undefined;
    const requested = threadId();
    const copies = local
      .drafts()
      .filter(
        (draft) =>
          [draft.threadId, draft.serverThreadId].includes(requested) ||
          (base && [draft.threadId, draft.serverThreadId].includes(base.db_id))
      );
    const { tracked, gone } = discarded();
    // A copy whose discard is pending is gone, though the queue has yet to admit
    // its delete, as after a reload.
    const edits = copies.filter(isListedLocalDraft);
    const messages = edits.map(localDraftMessage);
    if (!base) {
      const draft = edits.find((draft) => !draft.content.replying_to_id);
      if (!draft) return undefined;
      return {
        access_level: 'owner' as const,
        db_id: draft.serverThreadId ?? draft.threadId ?? requested,
        inbox_visible: false,
        has_received_mail: false,
        is_read: true,
        link_id: draft.inboxId ?? '',
        messages,
      };
    }
    const ids = new Set(
      copies
        .filter((draft) => draft.status !== 'synced')
        .flatMap((draft) => [draft.draftId, draft.serverDraftId])
    );
    const known = new Set(
      local.drafts().flatMap((draft) => [draft.draftId, draft.serverDraftId])
    );
    // A copy that never learned its server ID is the newest word on its
    // message: an unknown draft answering it is its own lost save, or another
    // device's that waits until the copy learns its ID. A retry shows on the
    // copy.
    const claimed = new Set(
      copies.flatMap((draft) =>
        draft.status !== 'synced' &&
        !draft.serverDraftId &&
        draft.content.replying_to_id
          ? [draft.content.replying_to_id]
          : []
      )
    );
    const hidden = (message: EmailThread['messages'][number]) =>
      message.is_draft &&
      (ids.has(message.db_id) ||
        tracked.has(message.db_id) ||
        gone.has(message.db_id) ||
        (!!message.replying_to_id &&
          claimed.has(message.replying_to_id) &&
          !known.has(message.db_id)));
    const shown = base.messages.filter((message) => !hidden(message));
    return copies.length || shown.length < base.messages.length
      ? {
          ...base,
          messages: [
            ...shown,
            ...messages.filter(
              (message) =>
                !base.messages.some(
                  (saved) => saved.db_id === message.db_id && !saved.is_draft
                )
            ),
          ],
        }
      : base;
  };
  // Memo equality prevents ordinary email refreshes from revalidating calendar state.
  const scheduling = createMemo(
    () => {
      const current = thread();
      return (
        current && {
          threadId: current.db_id,
          invitations: JSON.stringify(
            current.messages
              .filter((message) => message.calendar_invitations?.length)
              .map((message) => [message.db_id, message.calendar_invitations])
          ),
        }
      );
    },
    undefined,
    {
      equals: (a, b) =>
        a?.threadId === b?.threadId && a?.invitations === b?.invitations,
    }
  );
  // Only a change inside an already-loaded thread, never its first load or a switch.
  createEffect(
    on(scheduling, (next, previous) => {
      if (next && next.threadId === previous?.threadId)
        invalidateInvitationScheduling(next.threadId);
    })
  );
  const idsOf = (draft: LocalDraft) =>
    draft.serverDraftId
      ? [draft.draftId, draft.serverDraftId]
      : [draft.draftId];
  const refusedDiscards = createMemo(
    () =>
      local
        .drafts()
        .filter(
          (draft) =>
            draft.status === 'delete-failed' && !draftDiscardPending(draft)
        )
        .flatMap(idsOf),
    [],
    {
      equals: (a, b) =>
        a.length === b.length && a.every((id, at) => id === b[at]),
    }
  );
  const liveDrafts = createMemo(
    () =>
      local
        .drafts()
        .filter((draft) => !draftDiscardPending(draft))
        .map(idsOf),
    [],
    {
      equals: (a, b) =>
        a.length === b.length &&
        a.every((ids, at) => ids.join() === b[at].join()),
    }
  );
  return {
    id: () => thread()?.db_id ?? query.resolvedThreadId ?? threadId(),
    thread,
    refusedDiscards,
    liveDrafts,
    discardedDrafts,
    localDraftVersion: (draftId: string) => {
      const copy = local
        .drafts()
        .find((draft) => idsOf(draft).includes(draftId));
      return copy && { generation: copy.generation, revision: copy.revision };
    },
    // A first-use working copy may not have reached the mutation queue, so
    // its temporary thread ID can still return NOT_FOUND from the server.
    isLocalDraft: () =>
      query.resolvedThreadId === threadId() &&
      !!thread() &&
      local
        .drafts()
        .some(
          (draft) =>
            draft.threadId === threadId() &&
            !draft.serverDraftId &&
            !draft.serverThreadId &&
            !draft.content.replying_to_id &&
            draft.status !== 'synced'
        ),
    isError: () => query.isError && !thread(),
    isLoading: () => discoveringDrafts() || (query.isLoading && !thread()),
    isFetching: () => query.isFetching,
    isFetchingOlder: () => query.isFetchingNextPage,
    hasMore: () => query.hasNextPage,
    fetchOlder: async () => {
      await query.fetchNextPage();
    },
    refresh: async () => {
      await query.refetch();
    },
  };
}
