/**
 * Mail as the people area sees it: whoever wrote to the agent is someone it
 * has dealt with. Pure.
 */

import { userIdPrefix } from '../../context/user-id.ts';
import type { Said } from '../people/appraise.ts';
import type { MailWithBody } from './macro.ts';

const inbound = 'inbound';
/** A sender no person reads from: no-reply, notification and bounce addresses. */
const machine =
  /^(no-?reply|do-?not-?reply|donotreply|notifications?|notify|mailer-daemon|postmaster|bounces?)([+._-].*)?$/i;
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
 * users, so one person is one record. Undefined for the agent's own mail,
 * anything sent from its mailbox, and a no-reply or notification sender,
 * which is no person. The From header is the sender's claim, so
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
  if (
    sender === undefined ||
    sender.address === own.toLowerCase() ||
    machine.test(sender.address.split('@')[0] ?? '')
  )
    return undefined;
  return {
    id: `mail:${mail.id}`,
    sender_id: `${userIdPrefix}${sender.address}`,
    from: sender.name,
    at: mail.at ?? now,
    text: '',
    dm: true,
  };
};
