import { expect, test } from 'bun:test';
import { invoke } from '../../../../test/invoke.ts';
import {
  cancelQueuedEmail,
  listMyEmail,
  mailboxModule,
  myEmailAddress,
  readMyEmail,
  replyToMyEmail,
  sendMyEmail,
} from '../index.ts';
import type { Mail, Mailbox, MailWithBody } from '../macro.ts';

const inbound: Mail = {
  id: 'in-1',
  direction: 'inbound',
  untrusted: {
    from: 'person@example.org',
    to: ['agent@example.net'],
    cc: [],
    subject: 'Lunch?',
  },
};
const inboundBody: MailWithBody = {
  id: 'in-1',
  direction: 'inbound',
  threadId: 't-1',
  at: '2026-11-25T10:00:00Z',
  injectionRisk: 'none',
  untrusted: { ...inbound.untrusted, text: 'Free on Friday?' },
};

/** A fake mailbox that records every send, reply, cancel and receipt; `capped` queues them. */
const rig = ({
  capped = false,
  risk = 'none',
}: {
  readonly capped?: boolean;
  readonly risk?: MailWithBody['injectionRisk'];
} = {}) => {
  const sent: unknown[] = [];
  const filed: unknown[] = [];
  const replied: unknown[] = [];
  const cancelled: string[] = [];
  const mailbox: Mailbox = {
    info: async () => ({
      address: 'agent@example.net',
      notice: 'fake vendor, not live',
    }),
    list: async () => ({ messages: [inbound], nextCursor: undefined }),
    read: async (messageId) => {
      if (messageId !== inboundBody.id) throw new Error('not found');
      return { ...inboundBody, injectionRisk: risk };
    },
    send: async (message) => {
      sent.push(message);
      if (capped)
        return {
          status: 'queued',
          id: `queued-${sent.length}`,
          sendAt: '2026-11-25T11:00:00.000Z',
        };
      return { status: 'sent', id: `sent-${sent.length}`, threadId: 't-new' };
    },
    reply: async (messageId, message) => {
      replied.push({ messageId, ...message });
      if (capped)
        return {
          status: 'queued',
          id: `queued-reply-${replied.length}`,
          sendAt: '2026-11-25T11:00:00.000Z',
        };
      return {
        status: 'sent',
        id: `reply-${replied.length}`,
        threadId: 't-1',
      };
    },
    cancelQueued: async (queuedId) => {
      if (queuedId === 'queued-2') return 'sending';
      if (queuedId !== 'queued-1') throw new Error('not queued');
      cancelled.push(queuedId);
      return 'cancelled';
    },
    expect: async () => {},
  };
  const receipts = {
    record: async (receipt: unknown) => {
      filed.push(receipt);
    },
  };
  return { context: { mailbox, receipts }, sent, replied, cancelled, filed };
};

test("the mailbox reads only the agent's own mailbox, with what senders claim kept apart", async () => {
  const { context } = rig();
  expect(await myEmailAddress(context)).toEqual({
    address: 'agent@example.net',
    notice: 'fake vendor, not live',
  });
  expect(await invoke(mailboxModule, 'listMyEmail', context)).toEqual({
    kind: 'succeeded',
    output: { messages: [inbound], nextCursor: undefined },
  });
  expect(await listMyEmail(context, { limit: 5 })).toMatchObject({
    messages: [{ id: 'in-1' }],
  });
  expect(await readMyEmail(context, { messageId: 'in-1' })).toMatchObject({
    untrusted: { subject: 'Lunch?', text: 'Free on Friday?' },
  });
  // No function takes a mailbox, an address to read, or an account.
  expect(
    (
      await invoke(mailboxModule, 'listMyEmail', context, {
        mailbox: 'owner@example.com',
      })
    ).kind
  ).toBe('invalid');
});

test('an email and a reply go out at once, each under its purpose, each with a receipt for its wake', async () => {
  const { context, sent, replied, filed } = rig();
  expect(
    await sendMyEmail(context, {
      to: ['person@example.org'],
      subject: 'Friday',
      text: 'Friday works.',
      purpose: 'task t-1: confirm Friday',
    })
  ).toEqual({ status: 'sent', id: 'sent-1', threadId: 't-new' });
  expect(
    await replyToMyEmail(context, {
      messageId: 'in-1',
      text: 'Yes, Friday.',
      purpose: 'reply to in-1',
    })
  ).toEqual({ status: 'sent', id: 'reply-1', threadId: 't-1' });
  expect(sent).toEqual([
    {
      to: ['person@example.org'],
      cc: [],
      subject: 'Friday',
      text: 'Friday works.',
      purpose: 'task t-1: confirm Friday',
    },
  ]);
  expect(replied).toEqual([
    {
      messageId: 'in-1',
      text: 'Yes, Friday.',
      purpose: 'reply to in-1',
    },
  ]);
  expect(filed).toEqual([
    { kind: 'email', channelId: 'email', messageId: 'sent-1' },
    { kind: 'email', channelId: 'email', messageId: 'reply-1' },
  ]);
});

test('mail rated a medium or high injection risk is never replied to, whatever the agent was told', async () => {
  for (const risk of ['medium', 'high'] as const) {
    const { context, replied, filed } = rig({ risk });
    await expect(
      replyToMyEmail(context, {
        messageId: 'in-1',
        text: 'Yes, Friday.',
        purpose: 'reply to in-1',
      })
    ).rejects.toThrow(
      `Not sent: Macro rates message \`in-1\` a \`${risk}\` injection risk`
    );
    expect(replied).toEqual([]);
    expect(filed).toEqual([]);
  }
});

test('an email or a reply past the send caps is reported queued with when it goes out, and can be cancelled until it is being sent', async () => {
  const { context, cancelled } = rig({ capped: true });
  const note =
    'Queued past your send caps: it goes out at 2026-11-25T11:00:00.000Z. If it is no longer needed by then, cancel it with cancelQueuedEmail and its id.';

  expect(
    await invoke(mailboxModule, 'sendMyEmail', context, {
      to: ['person@example.org'],
      subject: 'Friday',
      text: 'Friday works.',
      purpose: 'task t-1: confirm Friday',
    })
  ).toEqual({
    kind: 'succeeded',
    output: {
      status: 'queued',
      id: 'queued-1',
      sendAt: '2026-11-25T11:00:00.000Z',
      note,
    },
  });
  expect(
    await replyToMyEmail(context, {
      messageId: 'in-1',
      text: 'Yes, Friday.',
      purpose: 'reply to in-1',
    })
  ).toEqual({
    status: 'queued',
    id: 'queued-reply-1',
    sendAt: '2026-11-25T11:00:00.000Z',
    note,
  });
  expect(await cancelQueuedEmail(context, { queuedId: 'queued-1' })).toEqual({
    status: 'cancelled',
    id: 'queued-1',
  });
  expect(await cancelQueuedEmail(context, { queuedId: 'queued-2' })).toEqual({
    status: 'sending',
    id: 'queued-2',
    note: 'Not cancelled: it is being sent now, so it goes out. Nothing to retry; tell whoever needs to know that it went.',
  });
  expect(
    (
      await invoke(mailboxModule, 'cancelQueuedEmail', context, {
        queuedId: 'sent-1',
      })
    ).kind
  ).toBe('failed');
  expect(cancelled).toEqual(['queued-1']);
});

test('a send without recipients, text or purpose goes nowhere, and never repeats an address', async () => {
  const { context, sent } = rig();
  const friday = {
    to: ['person@example.org'],
    subject: 'Friday',
    text: 'Friday works.',
    purpose: 'task t-1',
  };
  for (const input of [
    { ...friday, to: [] },
    { ...friday, to: ['not an address'] },
    { ...friday, subject: ' ' },
    { ...friday, text: '' },
    { ...friday, purpose: '' },
  ])
    expect(
      (await invoke(mailboxModule, 'sendMyEmail', context, input)).kind
    ).toBe('failed');
  expect(
    (
      await invoke(mailboxModule, 'sendMyEmail', context, {
        ...friday,
        purpose: undefined,
      })
    ).kind
  ).toBe('invalid');
  expect(
    await invoke(mailboxModule, 'sendMyEmail', context, {
      ...friday,
      to: ['person@example.org', 'secret name'],
    })
  ).toMatchObject({ error: expect.not.stringContaining('secret name') });
  expect(sent).toEqual([]);
});

test('the module tells the agent that its email is this mailbox, and never a connected inbox', () => {
  expect(mailboxModule.name).toBe('mailbox');
  expect(Object.keys(mailboxModule.functions).sort()).toEqual([
    'cancelQueuedEmail',
    'listMyEmail',
    'myEmailAddress',
    'readMyEmail',
    'replyToMyEmail',
    'sendMyEmail',
  ]);
  expect(mailboxModule.summary).toMatch(/your (own )?email/i);
  expect(mailboxModule.docs).toContain('Never use macro.email');
});
