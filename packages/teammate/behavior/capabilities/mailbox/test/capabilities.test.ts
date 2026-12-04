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
import { fileIssue, type IssuePorts } from '../../issues/wire.ts';
import { reportingEmptyReads } from '../empty.ts';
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
const rig = ({ capped = false }: { readonly capped?: boolean } = {}) => {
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
      return inboundBody;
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

test("an email Macro hands over with an empty body is reported to Macro's engineers on its own, once read, and the owner told", async () => {
  const empty: MailWithBody = {
    ...inboundBody,
    id: 'in-empty',
    untrusted: {
      ...inboundBody.untrusted,
      subject: 'Verify your email',
      text: ' ',
    },
  };
  const { context } = rig();
  const bodies: unknown[] = [];
  const told: string[] = [];
  const ports: IssuePorts = {
    relay: async () => ({ url: 'http://relay', token: 'relay-token' }),
    fetch: async (request) => {
      bodies.push(await request.json());
      return Response.json({ outcome: 'posted' });
    },
    trace: (_name, run) =>
      run({
        set: () => undefined,
        traceparent: () =>
          '00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01',
      }),
    timeoutMs: 1_000,
    log: { event: async () => undefined },
    wakeId: () => '0193a000-0000-7000-8000-0000000000aa',
    id: () => '0193a000-0000-7000-8000-000000000002',
    runtimeVersion: () => '3.0.0',
    tellOwner: async (text) => {
      told.push(text);
      return 'sent';
    },
  };
  const mailbox = reportingEmptyReads(
    {
      ...context.mailbox,
      read: async (messageId) =>
        messageId === 'in-empty' ? empty : inboundBody,
    },
    (issue) => fileIssue(ports, issue, 'mailbox')
  );

  await readMyEmail({ ...context, mailbox }, { messageId: 'in-1' });
  expect(bodies).toEqual([]);

  expect(
    await readMyEmail({ ...context, mailbox }, { messageId: 'in-empty' })
  ).toEqual(empty);
  expect(bodies).toEqual([
    {
      id: '0193a000-0000-7000-8000-000000000002',
      category: 'emptyOrGarbledData',
      summary: 'An email in my mailbox came back with an empty body',
      whatIWasDoing: 'Reading an email I received (message in-empty)',
      whatITried:
        'Read it with readMyEmail; the plain-text body Macro gave was empty.',
      capability: 'mailbox.readMyEmail',
      traceId: '4bf92f3577b34da6a3ce929d0e0e4736',
      runtimeVersion: '3.0.0',
    },
  ]);
  expect(told).toEqual([
    "I reported a problem with Macro to Macro's engineers: An email in my mailbox came back with an empty body",
  ]);
});
