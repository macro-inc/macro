import { createSignal } from 'solid-js';
import type {
  EmailComposeContext,
  OutgoingEmail,
} from '../../email-compose/context/compose-capabilities';
import type { EmailMessage } from '../../email-message/core/email-message';
import { createOptimisticThreadSend } from '../../email-thread/primitives/optimistic-send';
import { message, thread } from '../../email-thread/tests/fixtures';
import { fixtureCompose, mountThreadFixture } from './thread-fixture';

declare global {
  interface Window {
    /** Sends wait for `acceptSend`, oldest first, instead of being accepted at once. */
    holdSends?: boolean;
    acceptSend: () => void;
    /** Sends reach the outbox only on `writeOutbox`, oldest first, as the
     *  real outbox shows one once its draft is saved and its entry written. */
    holdOutbox?: boolean;
    writeOutbox: () => void;
    /** The server's answer to the oldest send reaches the outbox: the id it
     *  gave the reply and when the reply goes out. */
    answerSend: (serverId: string) => void;
    /** A thread read shows the server's copy of the oldest send, held for
     *  delivery until its undo window ends. */
    readHeldCopy: (serverId: string) => void;
    deliverSend: (serverId?: string) => void;
    cancelSend: () => void;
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
const outboxWrites: (() => void)[] = [];
const UNDO_WINDOW_MS = 10_000;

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
      if (window.holdOutbox)
        await new Promise<void>((resolve) => {
          outboxWrites.push(resolve);
        });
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
window.writeOutbox = () => outboxWrites.shift()?.();

window.answerSend = (serverId) => {
  const send = outgoing()[0];
  if (!send) return;
  setOutgoing((list) =>
    list.map((row) =>
      row === send
        ? {
            ...row,
            messageIds: [...new Set([...row.messageIds, serverId])],
            sendTime: new Date(Date.now() + UNDO_WINDOW_MS).toISOString(),
          }
        : row
    )
  );
};

/** The server's copy of the oldest send, as a thread read shows it. */
const serverCopy = (send: OutgoingEmail, id: string, delivered: boolean) => {
  const now = new Date().toISOString();
  return message(id, {
    from: { email: 'viewer@example.com', name: 'Viewer' },
    created_at: now,
    updated_at: now,
    sent_at: now,
    internal_date_ts: delivered ? now : null,
    scheduled_send_time: delivered
      ? null
      : (send.sendTime ?? new Date(Date.now() + UNDO_WINDOW_MS).toISOString()),
    scheduled_send_status: delivered ? null : 'pending',
    body_html_sanitized: send.message.body_html_sanitized,
    replying_to_id: send.message.replying_to_id,
    is_read: true,
  });
};

const showServerCopy = (copy: EmailMessage) =>
  setCurrent(
    thread([
      ...current().messages.filter((shown) => shown.db_id !== copy.db_id),
      copy,
    ])
  );

window.readHeldCopy = (serverId) => {
  const send = outgoing()[0];
  if (send) showServerCopy(serverCopy(send, serverId, false));
};

// The outbox withdraws the card before the thread read includes the restored draft.
window.cancelSend = () => setOutgoing((list) => list.slice(1));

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
  showServerCopy(serverCopy(send, id, true));
  setOutgoing((list) =>
    list.filter((row) => row.sendAttemptId !== send.sendAttemptId)
  );
};

mountThreadFixture(current, {
  compose,
  source: (base) => createOptimisticThreadSend(base, compose),
});
