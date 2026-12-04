/**
 * The agent's own mailbox, in the eval world: an empty inbox at a fixed
 * address, and sends that are recorded, never delivered. Each mirrors the
 * mailbox capability's function of its name.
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
import { mirror } from './mirror.ts';
import { record, type WorldContext } from './state.ts';

export const myEmailAddress = async ({
  world,
}: WorldContext): Promise<MailboxInfo> => ({
  address: `${world.seed.me.replace(/^macro\|/, '')}`,
  notice: undefined,
});

export const listMyEmail = async (
  _context: WorldContext,
  _page: { readonly cursor?: string; readonly limit?: number } = {}
): Promise<MailPage> => ({ messages: [], nextCursor: undefined });

export const readMyEmail = async (
  _context: WorldContext,
  { messageId }: { readonly messageId: string }
): Promise<MailWithBody> => {
  throw new Error(`no message ${messageId}`);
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
  _context: WorldContext,
  {
    messageId,
  }: {
    readonly messageId: string;
    readonly text: string;
    readonly purpose: string;
  }
): Promise<SendReport> => {
  throw new Error(`no message ${messageId}`);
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
