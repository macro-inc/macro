import type { EmailMessage } from '../../email-message/core/email-message';
import { isViewerAddress } from '../../email-message/core/email-user';
import type { EmailThread } from './email-thread';

/**
 * Sender actions target the earliest sender other than the viewer: the
 * inbox's own address or any other address of theirs. With no inbox address
 * the viewer is unknown, so no sender is.
 */
export function selectThreadSender(
  thread: EmailThread,
  viewerEmail?: string,
  ...otherViewerEmails: (string | undefined)[]
) {
  if (!viewerEmail) return undefined;
  const viewer = [viewerEmail, ...otherViewerEmails];
  return selectThreadMessages(thread).messages.find(
    (message) =>
      message.from?.email &&
      !viewer.some((email) => isViewerAddress(message.from?.email, email))
  )?.from?.email;
}

/**
 * Everyone the thread's sent and received messages were from, to or cc'd,
 * earliest first and each address once, without the viewer's own addresses.
 * Bcc stays out: those recipients were hidden from the others.
 */
export function selectThreadParticipants(
  thread: EmailThread,
  ...viewerEmails: (string | undefined)[]
) {
  const participants = new Map<string, string>();
  for (const message of selectThreadMessages(thread).filtered) {
    for (const contact of [
      ...(message.from ? [message.from] : []),
      ...message.to,
      ...message.cc,
    ]) {
      const key = contact.email.toLowerCase();
      if (
        !contact.email ||
        participants.has(key) ||
        viewerEmails.some((email) => isViewerAddress(contact.email, email))
      ) {
        continue;
      }
      participants.set(key, contact.email);
    }
  }
  return [...participants.values()];
}

/**
 * The message a thread downloads as `.eml`: the newest one sent or received,
 * which quotes the conversation before it. Drafts and sends still on their
 * way have no provider copy yet.
 */
export function selectEmlMessage(thread: EmailThread) {
  let newest: EmailMessage | undefined;
  for (const message of selectThreadMessages(thread).messages) {
    if (message.is_draft || !message.provider_id) continue;
    if (!newest || messageTime(message) >= messageTime(newest)) {
      newest = message;
    }
  }
  return newest;
}

/**
 * When a message happened, falling back to when Macro first saw it. A send
 * still in its undo window counts from when it goes out, about the time its
 * delivery will date it, so it doesn't move past mail that arrives meanwhile
 * or past the next reply sent before it goes out.
 */
export function messageTime(message: EmailMessage) {
  const goesOut = message.is_draft ? null : message.scheduled_send_time;
  return Date.parse(
    goesOut ?? message.internal_date_ts ?? message.sent_at ?? message.created_at
  );
}

/** Select chronological messages and reply drafts without mutating the source. */
export function selectThreadMessages(thread: EmailThread) {
  const messages = thread.messages.filter(
    (message) => message.operation?.state !== 'DELETED'
  );
  // Sort all messages by recency
  // Provider times can be whole seconds. Ties go to the id (UUIDv7, so storage
  // order), the reverse of the server's (time, id) descending page order.
  messages.sort(
    (a, b) =>
      messageTime(a) - messageTime(b) ||
      (a.db_id < b.db_id ? -1 : a.db_id > b.db_id ? 1 : 0)
  );

  const filtered = [];
  const messageDraftMap: Record<string, EmailMessage> = {};

  for (const message of messages) {
    if (!message.is_draft) {
      filtered.push(message);
      continue;
    }

    if (message.body_html_sanitized?.trim().length === 0) {
      continue;
    }

    const replyingToId = message.replying_to_id;

    if (!replyingToId) continue;

    const previous = messageDraftMap[replyingToId];
    if (
      !previous ||
      Date.parse(message.updated_at) > Date.parse(previous.updated_at)
    ) {
      messageDraftMap[replyingToId] = message;
    }
  }

  return {
    ...thread,
    messages: messages,
    filtered: filtered,
    draftMap: messageDraftMap,
  };
}
