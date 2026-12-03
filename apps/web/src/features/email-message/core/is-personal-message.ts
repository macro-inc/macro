import type { EmailMessage } from '@app/features/email-message/core/email-message';

/** Whether the provider files the message as personal mail: Gmail's Primary
 * tab (the `CATEGORY_PERSONAL` label) or Outlook's Focused tab. */
function isProviderPersonal(message: EmailMessage): boolean {
  return (
    message.provider_focused ||
    message.labels.some((l) => l.name === 'CATEGORY_PERSONAL')
  );
}

/** Senders with at least one provider-personal message in the thread.
 * Providers classify identical messages inconsistently, so one personal
 * message makes every message from that sender personal. */
export function personalSendersOf(messages: EmailMessage[]): Set<string> {
  const senders = new Set<string>();
  for (const message of messages) {
    const email = message.from?.email?.toLowerCase();
    if (email && isProviderPersonal(message)) senders.add(email);
  }
  return senders;
}

/** Personal messages get theme-adapted rendering (vs the forced white panel
 * for table-layout marketing emails). Mirrored between the message view and
 * the compose quote. */
export function isPersonalMessage(
  message: EmailMessage,
  userEmail: string | undefined,
  personalSenders: Set<string>
): boolean {
  const senderEmail = message.from?.email?.toLowerCase();
  return (
    (senderEmail !== undefined && senderEmail === userEmail?.toLowerCase()) ||
    isProviderPersonal(message) ||
    (senderEmail !== undefined && personalSenders.has(senderEmail))
  );
}
