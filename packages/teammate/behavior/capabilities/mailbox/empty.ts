/**
 * An email that comes back with no body is Macro's to fix, not the
 * teammate's: the mailbox lost it (an HTML-only message whose text Macro
 * never made, say). Reads report it to Macro's engineers on their own, so
 * a sign-up stuck on an empty verification email is heard of at Macro.
 */
import type { Issue } from '../issues/wire.ts';
import type { Mailbox, MailWithBody } from './macro.ts';

/** Whether Macro handed over a message someone sent with nothing in its body. */
export const emptyBody = (message: MailWithBody): boolean =>
  message.direction === 'inbound' && message.untrusted.text.trim() === '';

/** What is reported for such a message: its id, never what it holds. */
export const emptyBodyIssue = (message: MailWithBody): Issue => ({
  summary: 'An email in my mailbox came back with an empty body',
  category: 'emptyOrGarbledData',
  capability: 'mailbox.readMyEmail',
  whatIWasDoing: `Reading an email I received (message ${message.id})`,
  whatITried:
    'Read it with readMyEmail; the plain-text body Macro gave was empty.',
});

/** `mailbox`, whose reads report a message with an empty body, then hand it over as read. */
export const reportingEmptyReads = (
  mailbox: Mailbox,
  report: (issue: Issue) => Promise<unknown>
): Mailbox => ({
  ...mailbox,
  read: async (messageId) => {
    const message = await mailbox.read(messageId);
    if (emptyBody(message)) await report(emptyBodyIssue(message));
    return message;
  },
});
