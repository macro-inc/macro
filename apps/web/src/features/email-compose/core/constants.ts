import type { UserProvider } from '@service-email/generated/schemas';
import { match } from 'ts-pattern';

export const MACRO_EMAIL_SIGNATURE = '-- Sent with Macro';

export const MAX_ATTACHMENTS_BYTES_SIZE = 18_000_000;
// Raw bytes the provider will still deliver once base64 adds about a third:
// Gmail caps a message's attachments at 25 MB; Exchange Online sends at most
// 35 MB by default and Outlook.com attachments stop at 25 MB. Graph accepts
// uploads up to 150 MB, but the mailbox bounces anything over its send size.
export function attachmentLimitBytes(provider?: UserProvider): number {
  return match(provider)
    .with('OUTLOOK', () => 25_000_000)
    .with('GMAIL', 'IMAP', undefined, () => MAX_ATTACHMENTS_BYTES_SIZE)
    .exhaustive();
}

// Exchange stores at most 255 characters of a subject. Gmail has no documented
// subject limit short of its message size cap.
export function subjectLimitChars(provider?: UserProvider): number | undefined {
  return match(provider)
    .with('OUTLOOK', () => 255)
    .with('GMAIL', 'IMAP', undefined, () => undefined)
    .exhaustive();
}

// Stable id for the compose "To" input so the create gesture can focus it
// synchronously on iOS (the virtual keyboard only opens within a user gesture).
export const EMAIL_COMPOSE_TO_INPUT_ID = 'email-compose-to-input';
// Every composer's To field shares the id, so match all of them.
export const EMAIL_COMPOSE_TO_INPUT_SELECTOR = `[id="${EMAIL_COMPOSE_TO_INPUT_ID}"]`;
// On a phone, a To row that has recipients shows this summary in place of the input.
export const EMAIL_COMPOSE_TO_SUMMARY_ID = 'email-compose-to-summary';
export const EMAIL_COMPOSE_TO_SUMMARY_SELECTOR = `[id="${EMAIL_COMPOSE_TO_SUMMARY_ID}"]`;
