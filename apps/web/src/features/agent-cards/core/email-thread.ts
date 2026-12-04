import { representativeThreadMessage } from '@queries/email/thread-subject';

/** The fields of a thread message an email card reads. */
export type EmailCardMessage = {
  subject?: string | null;
  snippet?: string | null;
  is_draft: boolean;
  sent_at?: string | null;
  internal_date_ts?: string | null;
  from?: { email: string; name?: string | null } | null;
  to: ReadonlyArray<{ email: string; name?: string | null }>;
};

/** What an email thread card shows. */
export type EmailThreadSummary = {
  /** Empty when no message in the thread has a subject. */
  subject: string;
  /** Who wrote and received the thread's messages, senders first. */
  participants: string[];
  /** When the newest sent message went out. */
  lastMessageAt: Date | undefined;
  /** The newest sent message's opening text. */
  excerpt: string;
};

function contactName(contact: { email: string; name?: string | null }) {
  return contact.name?.trim() || contact.email;
}

/**
 * Summarises a thread whose messages come newest first, as the thread
 * query returns them. Drafts are the viewer's own unsent text: they never
 * set the time or the excerpt, nor add people.
 */
export function emailThreadSummary(
  messages: ReadonlyArray<EmailCardMessage>
): EmailThreadSummary {
  const sent = messages.filter((message) => !message.is_draft);
  const newest = sent[0];
  const when = newest?.sent_at ?? newest?.internal_date_ts;

  // One entry per address, senders first so a long recipient list never
  // hides who wrote; the first message that names a person names them.
  const contacts = [
    ...sent.flatMap((message) => (message.from ? [message.from] : [])),
    ...sent.flatMap((message) => message.to),
  ];
  const names = new Map<string, string>();
  for (const contact of contacts) {
    const address = contact.email.toLowerCase();
    const known = names.get(address);
    if (!known || known === contact.email) {
      names.set(address, contactName(contact));
    }
  }

  return {
    subject: representativeThreadMessage(messages)?.subject?.trim() ?? '',
    participants: [...names.values()],
    lastMessageAt: when ? new Date(when) : undefined,
    excerpt: newest?.snippet?.trim() ?? '',
  };
}
