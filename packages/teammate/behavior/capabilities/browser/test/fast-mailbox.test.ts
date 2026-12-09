import { expect, test } from 'bun:test';
import type { Mail, Mailbox, MailWithBody } from '../../mailbox/macro.ts';
import { beginMail, codeIn } from '../fast/mailbox.ts';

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
      injectionRisk: 'none',
      untrusted: { ...message(id).untrusted, text: bodies[id] ?? '' },
    }),
    send: async () => ({ status: 'sent', id: 's' }),
    reply: async () => ({ status: 'sent', id: 'r' }),
    cancelQueued: async () => 'cancelled',
    expect: async () => {},
  };
  let clock = 0;
  const mail = await beginMail({
    mailbox,
    sleep: async (milliseconds) => {
      clock += milliseconds;
      listing = [message('spam'), message('new'), message('old')];
    },
    now: () => clock,
  });
  expect(await mail.address()).toBe('jev@agents.example.com');
  expect(await mail.code()).toBe('482-913');
});

test('a code is read off the mail by its shape and its label', () => {
  expect(codeIn('Your confirmation code is TVA-DEW. It expires soon.')).toBe(
    'TVA-DEW'
  );
  expect(codeIn('Order 20261201 shipped. Your verification code: 482913')).toBe(
    '482913'
  );
  expect(codeIn('Use 739102 to sign in')).toBe('739102');
  expect(codeIn('Invoice 1234 and order 5678, no code here')).toBeUndefined();
});

test('a code behind a full page of newer mail is still found', async () => {
  const newer = Array.from({ length: 20 }, (_, index) =>
    message(`news-${index}`)
  );
  let arrived = false;
  const mailbox: Mailbox = {
    info: async () => ({
      address: 'jev@agents.example.com',
      notice: undefined,
    }),
    list: async ({ cursor }) => {
      if (!arrived)
        return { messages: [message('old')], nextCursor: undefined };
      return cursor === undefined
        ? { messages: newer, nextCursor: 'second' }
        : {
            messages: [message('code'), message('old')],
            nextCursor: undefined,
          };
    },
    read: async (id): Promise<MailWithBody> => ({
      id,
      direction: 'inbound',
      threadId: undefined,
      at: undefined,
      injectionRisk: 'none',
      untrusted: {
        ...message(id).untrusted,
        text: id === 'code' ? 'Your verification code: 482913' : 'Newsletter',
      },
    }),
    send: async () => ({ status: 'sent', id: 's' }),
    reply: async () => ({ status: 'sent', id: 'r' }),
    cancelQueued: async () => 'cancelled',
    expect: async () => {},
  };
  let clock = 0;
  const mail = await beginMail({
    mailbox,
    sleep: async (milliseconds) => {
      clock += milliseconds;
      arrived = true;
    },
    now: () => clock,
  });
  expect(await mail.code()).toBe('482913');
});

test('a code is offered until it is entered, and never after', async () => {
  let listing: Mail[] = [];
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
      injectionRisk: 'none',
      untrusted: {
        ...message(id).untrusted,
        text: id === 'second' ? 'Your code is 222222' : 'Your code is 111111',
      },
    }),
    send: async () => ({ status: 'sent', id: 's' }),
    reply: async () => ({ status: 'sent', id: 'r' }),
    cancelQueued: async () => 'cancelled',
    expect: async () => {},
  };
  let clock = 0;
  const mail = await beginMail({
    mailbox,
    sleep: async (milliseconds) => {
      clock += milliseconds;
    },
    now: () => clock,
  });
  listing = [message('first')];
  expect(await mail.code()).toBe('111111');
  expect(await mail.code()).toBe('111111');
  mail.entered();
  expect(await mail.code()).toBeUndefined();
  listing = [message('resent'), message('first')];
  expect(await mail.code()).toBeUndefined();
  listing = [message('second'), message('resent'), message('first')];
  expect(await mail.code()).toBe('222222');
});
