import type { UserProvider } from '@service-email/generated/schemas';
import type { EmailMessage } from '../../email-message/core/email-message';

export type EmailSenderAddress = {
  email_address: string;
  displayName?: string;
};

export type SenderInbox = {
  id: string;
  email_address: string;
  displayName?: string;
  photo_url?: string | null;
  provider?: UserProvider;
  /** null means this inbox's provider lookup failed; undefined is not loaded. */
  sendAs?: readonly EmailSenderAddress[] | null;
};

/** An alias's own signature; the address is lower case. */
export type AliasSignature = {
  email_address: string;
  signature: string;
};

export type SignatureSettings = {
  signature?: string | null;
  alias_signatures?: readonly AliasSignature[] | null;
};

/** The signature a message from `sender` carries: the alias's own when it
 * has one, else the inbox's. Mirrors the server's choice on send. */
export function signatureForSender(
  settings: SignatureSettings | undefined,
  sender: string | undefined
): string | undefined {
  const address = sender?.toLowerCase();
  const aliasSignature = settings?.alias_signatures?.find(
    (alias) => alias.email_address.toLowerCase() === address
  )?.signature;
  return aliasSignature?.trim()
    ? aliasSignature
    : settings?.signature || undefined;
}

export type FromInboxOption = EmailSenderAddress & {
  id: string;
  inboxId: string;
  photo_url?: string | null;
  provider?: UserProvider;
  isAlias: boolean;
};

export function fromInboxOptions(
  inboxes: readonly SenderInbox[]
): FromInboxOption[] {
  return [...inboxes]
    .sort((a, b) => a.email_address.localeCompare(b.email_address))
    .flatMap((inbox) => {
      const seen = new Set([inbox.email_address.toLowerCase()]);
      const aliases = [...(inbox.sendAs ?? [])]
        .sort((a, b) => a.email_address.localeCompare(b.email_address))
        .filter((alias) => {
          const address = alias.email_address.toLowerCase();
          if (seen.has(address)) return false;
          seen.add(address);
          return true;
        });
      return [
        {
          id: inbox.id,
          inboxId: inbox.id,
          email_address: inbox.email_address,
          displayName: inbox.displayName,
          photo_url: inbox.photo_url,
          provider: inbox.provider,
          isAlias: false,
        },
        ...aliases.map((alias) => ({
          ...alias,
          id: `${inbox.id}:${alias.email_address.toLowerCase()}`,
          inboxId: inbox.id,
          photo_url: inbox.photo_url,
          provider: inbox.provider,
          isAlias: true,
        })),
      ];
    });
}

/**
 * The inbox a reply to `message` sends from before the user picks another: the
 * one holding the message, or for a thread shared from someone else's inbox,
 * the viewer's primary inbox, else their first.
 */
export function defaultReplyInbox<T extends SenderInbox>(
  inboxes: readonly T[],
  message: EmailMessage | undefined,
  primaryInboxId: string | undefined
): T | undefined {
  return (
    inboxes.find((inbox) => inbox.id === message?.link_id) ??
    inboxes.find((inbox) => inbox.id === primaryInboxId) ??
    inboxes[0]
  );
}

/** An inbox's own address and its send-as aliases. */
export function inboxAddresses(inbox: SenderInbox | undefined): string[] {
  if (!inbox) return [];
  return [
    inbox.email_address,
    ...(inbox.sendAs ?? []).map((alias) => alias.email_address),
  ];
}

/** Match only within the thread's inbox, never an unrelated connected account.
 * An outgoing message preserves its own From address. Otherwise To precedes Cc/Bcc,
 * with aliases preferred over the primary address within each recipient group. */
export function replySenderAddress(
  inbox: SenderInbox | undefined,
  message: EmailMessage | undefined
): string | undefined {
  if (!inbox) return undefined;
  const aliases = (inbox.sendAs ?? []).filter(
    (alias) =>
      alias.email_address.toLowerCase() !== inbox.email_address.toLowerCase()
  );
  const senders = [...aliases, inbox];
  const ownFrom = senders.find(
    (sender) =>
      sender.email_address.toLowerCase() === message?.from?.email.toLowerCase()
  );
  if (ownFrom) return ownFrom.email_address;
  for (const recipients of [message?.to, message?.cc, message?.bcc]) {
    const addresses = new Set(
      recipients?.map((contact) => contact.email.toLowerCase())
    );
    const match = senders.find((sender) =>
      addresses.has(sender.email_address.toLowerCase())
    );
    if (match) return match.email_address;
  }
  return inbox.email_address;
}
