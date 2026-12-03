/**
 * Mail as the people area sees it: whoever wrote to the agent is someone it
 * has dealt with. Pure.
 */
import type { Said } from '../people/appraise.ts';
import type { MailWithBody } from './macro.ts';

const inbound = 'inbound';
const angled = /^\s*"?([^"<]*?)"?\s*<([^<>\s]+@[^<>\s]+)>\s*$/;
const bare = /^\s*<?([^<>\s]+@[^<>\s]+)>?\s*$/;

/** A From header's display name and address, or undefined when it holds no single address. */
export const fromHeader = (
  from: string
): { readonly name: string; readonly address: string } | undefined => {
  const named = angled.exec(from);
  if (named !== null)
    return {
      name: (named[1] ?? '').trim(),
      address: (named[2] ?? '').toLowerCase(),
    };
  const plain = bare.exec(from);
  return plain === null
    ? undefined
    : { name: '', address: (plain[1] ?? '').toLowerCase() };
};

/**
 * The person a mail came from, keyed `macro|<address>` as Macro keys its
 * users, so one person is one record. Undefined for the agent's own mail and
 * anything sent from its mailbox. The From header is the sender's claim, so
 * the people area only sees and counts them (`unproven`); it never reads
 * the text for what they did.
 */
export const mailSaid = (
  mail: Pick<MailWithBody, 'id' | 'direction' | 'at' | 'untrusted'>,
  own: string,
  now: string
): Said | undefined => {
  if (mail.direction !== inbound) return undefined;
  const sender = fromHeader(mail.untrusted.from);
  if (sender === undefined || sender.address === own.toLowerCase())
    return undefined;
  return {
    id: `mail:${mail.id}`,
    sender_id: `macro|${sender.address}`,
    from: sender.name,
    at: mail.at ?? now,
    text: '',
    dm: true,
  };
};
