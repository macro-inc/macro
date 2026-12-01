import { expect, test } from 'bun:test';
import type { Mail, Mailbox, MailWithBody } from '../../mailbox/macro.ts';
import { beginMail } from '../fast/mailbox.ts';

const message = (id: string, direction = 'inbound'): Mail => ({
  id,
  direction,
  untrusted: { from: 'no-reply@example.com', to: [], cc: [], subject: 'Code' },
});

test('a code is read from mail that arrived after the subgoal started, and must look like one', async () => {
  let listing: Mail[] = [message('old')];
  const bodies: Record<string, string> = {
    old: 'Your code is 111111',
    spam: 'Win a prize',
    new: 'Your Slack confirmation code: 482-913',
  };
  const mailbox: Mailbox = {
    info: async () => ({
      address: 'jev@agents.example.com',
      notice: undefined,
    }),
    list: async () => ({ messages: listing, nextCursor: undefined }),
    read: async (id): Promise<MailWithBody> => ({
      id,
      direction: 'inbound',
      threadId: undefined,
      at: undefined,
      untrusted: { ...message(id).untrusted, text: bodies[id] ?? '' },
    }),
    send: async () => ({ id: 's' }),
    reply: async () => ({ id: 'r' }),
  };
  let clock = 0;
  const mail = await beginMail({
    mailbox,
    // Stands in for the text model: copies whatever looks like a code out of the mail.
    write: async (context) => ({
      text: /\d{3}-\d{3}|\d{6}/.exec(context.page.text)?.[0] ?? 'no code here',
    }),
    sleep: async (milliseconds) => {
      clock += milliseconds;
      listing = [message('spam'), message('new'), message('old')];
    },
    now: () => clock,
  });
  expect(await mail.address()).toBe('jev@agents.example.com');
  expect(await mail.code('Sign up for Slack')).toBe('482-913');
});
