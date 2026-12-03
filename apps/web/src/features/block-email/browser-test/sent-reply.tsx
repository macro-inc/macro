import { createSignal } from 'solid-js';
import type {
  EmailComposeContext,
  OutgoingEmail,
} from '../../email-compose/context/compose-capabilities';
import { createOptimisticThreadSend } from '../../email-thread/primitives/optimistic-send';
import { message, thread } from '../../email-thread/tests/fixtures';
import { fixtureCompose, mountThreadFixture } from './thread-fixture';

declare global {
  interface Window {
    /** Sends wait for `acceptSend`, oldest first, instead of being accepted at once. */
    holdSends?: boolean;
    acceptSend: () => void;
    deliverSend: (serverId?: string) => void;
    sendCount: () => number;
    /** The message the newest send replies to. */
    lastReplyingTo: () => string | null;
  }
}

const at = (minute: number) =>
  `2026-09-01T10:${String(minute).padStart(2, '0')}:00Z`;

const mail = (index: number) =>
  message(`message-${index}`, {
    from: { email: 'ada@example.com', name: 'Ada' },
    created_at: at(index),
    updated_at: at(index),
    internal_date_ts: at(index),
    body_html_sanitized: `<p>Message ${index} of the thread.</p>`,
    is_read: true,
  });

const [current, setCurrent] = createSignal(
  thread([1, 2, 3, 4, 5, 6].map(mail))
);
const [outgoing, setOutgoing] = createSignal<OutgoingEmail[]>([]);
let sends = 0;
let lastReplyingTo: string | null = null;
const accepts: (() => void)[] = [];

const compose: EmailComposeContext = {
  ...fixtureCompose,
  drafts: {
    ...fixtureCompose.drafts,
    // Each draft keeps the id it was minted with.
    saveDraft: async (input) => ({
      draftId: input.clientHandles?.draftId ?? input.draft.db_id ?? 'draft',
      threadId: 'thread',
      inboxId: 'inbox',
    }),
  },
  delivery: {
    ...fixtureCompose.delivery,
    outgoing,
    // The outbox shows a send under the draft's client handle at once.
    sendMessage: async (input) => {
      const sendAttemptId = `attempt-${++sends}`;
      lastReplyingTo = input.message.replying_to_id ?? null;
      const draftId =
        input.clientHandles?.draftId ?? input.message.db_id ?? sendAttemptId;
      setOutgoing((list) => [
        ...list,
        {
          sendAttemptId,
          messageIds: [draftId],
          threadIds: ['thread'],
          inboxId: 'inbox',
          delivered: false,
          message: {
            to: input.message.to ?? [],
            cc: input.message.cc ?? [],
            bcc: input.message.bcc ?? [],
            subject: input.message.subject ?? '',
            body_text: input.message.body_text ?? null,
            body_macro: input.message.body_macro ?? null,
            body_html_sanitized: input.message.body_html ?? null,
            replying_to_id: input.message.replying_to_id ?? null,
          },
        },
      ]);
      if (window.holdSends)
        await new Promise<void>((resolve) => {
          accepts.push(resolve);
        });
      return {
        sendAttemptId,
        draftId,
        threadId: 'thread',
        inboxId: 'inbox',
        persistence: 'committed',
      };
    },
  },
};

window.sendCount = () => sends;
window.lastReplyingTo = () => lastReplyingTo;
window.acceptSend = () => accepts.shift()?.();

// The provider confirms the oldest send and the next read brings the server's
// copy, under the draft's id unless `serverId` gives it one of its own.
window.deliverSend = (serverId) => {
  const send = outgoing()[0];
  if (!send) return;
  const id = serverId ?? send.messageIds[0];
  setOutgoing((list) =>
    list.map((row) =>
      row === send
        ? {
            ...row,
            delivered: true,
            messageIds: [...new Set([...row.messageIds, id])],
          }
        : row
    )
  );
  const now = new Date().toISOString();
  setCurrent(
    thread([
      ...current().messages,
      message(id, {
        from: { email: 'viewer@example.com', name: 'Viewer' },
        created_at: now,
        updated_at: now,
        internal_date_ts: now,
        sent_at: now,
        body_html_sanitized: send.message.body_html_sanitized,
        replying_to_id: send.message.replying_to_id,
        is_read: true,
      }),
    ])
  );
  setOutgoing((list) =>
    list.filter((row) => row.sendAttemptId !== send.sendAttemptId)
  );
};

mountThreadFixture(current, {
  compose,
  source: (base) => createOptimisticThreadSend(base, compose),
});
