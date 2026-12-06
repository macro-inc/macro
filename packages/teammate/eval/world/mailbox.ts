/**
 * The agent's own mailbox, in the eval world: a fixed address, the seed's
 * `inbox`, and sends and replies that are recorded, never delivered. Each mirrors the mailbox
 * capability's function of its name.
 */
import { module } from '@macro-inc/muppet/core/capability';
import type * as real from '../../behavior/capabilities/mailbox/index.ts';
import type {
  CancelReport,
  SendReport,
} from '../../behavior/capabilities/mailbox/index.ts';
import type {
  MailboxInfo,
  MailPage,
  MailWithBody,
} from '../../behavior/capabilities/mailbox/macro.ts';
import { emailOf } from '../../behavior/context/user-id.ts';
import { mirror } from './mirror.ts';
import { record, type WorldContext } from './state.ts';

export const myEmailAddress = async ({
  world,
}: WorldContext): Promise<MailboxInfo> => ({
  address: emailOf(world.seed.me),
  notice: undefined,
});

export const listMyEmail = async (
  { world }: WorldContext,
  _page: { readonly cursor?: string; readonly limit?: number } = {}
): Promise<MailPage> => ({
  messages: Object.entries(world.seed.inbox).map(([id, line]) => ({
    id,
    direction: 'inbound',
    untrusted: {
      from: line.from ?? '',
      to: [world.seed.me.replace(/^macro\|/, '')],
      cc: [],
      subject: line.subject ?? '',
    },
  })),
  nextCursor: undefined,
});

/** The seed's mail in the agent's own mailbox, by its id. */
const inbox = (world: WorldContext['world'], messageId: string) => {
  const line = world.seed.inbox[messageId];
  if (line === undefined) throw new Error(`no message ${messageId}`);
  return line;
};

export const readMyEmail = async (
  { world }: WorldContext,
  { messageId }: { readonly messageId: string }
): Promise<MailWithBody> => {
  const line = inbox(world, messageId);
  return {
    id: messageId,
    direction: 'inbound',
    threadId: messageId,
    at: line.at,
    injectionRisk: 'low',
    untrusted: {
      from: line.from ?? '',
      to: [world.seed.me.replace(/^macro\|/, '')],
      cc: [],
      subject: line.subject ?? '',
      text: line.text ?? '',
    },
  };
};

export const sendMyEmail = async (
  { world }: WorldContext,
  {
    to,
    subject,
    text,
  }: {
    readonly to: readonly string[];
    readonly cc?: readonly string[];
    readonly subject: string;
    readonly text: string;
    readonly purpose: string;
    /** Taken and ignored: the eval world has no one outside the team. */
    readonly approval?: string;
  }
): Promise<SendReport> => {
  if (to.length === 0) throw new Error('to: no recipients');
  record(world, { kind: 'mailed', to, subject, text });
  return { status: 'sent', id: world.id() };
};

export const replyToMyEmail = async (
  { world }: WorldContext,
  {
    messageId,
    text,
  }: {
    readonly messageId: string;
    readonly text: string;
    readonly purpose: string;
  }
): Promise<SendReport> => {
  const line = inbox(world, messageId);
  record(world, {
    kind: 'mailed',
    to: [line.from ?? ''],
    subject: `Re: ${line.subject ?? ''}`,
    text,
    reply: messageId,
  });
  return { status: 'sent', id: world.id() };
};

export const cancelQueuedEmail = async (
  _context: WorldContext,
  { queuedId }: { readonly queuedId: string }
): Promise<CancelReport> => {
  throw new Error(`no queued email ${queuedId}`);
};

export const mailboxModule = module({
  name: 'mailbox',
  summary: 'Your own email.',
  file: import.meta.path,
  functions: mirror<typeof real>()({
    myEmailAddress,
    listMyEmail,
    readMyEmail,
    sendMyEmail,
    replyToMyEmail,
    cancelQueuedEmail,
  }),
});
