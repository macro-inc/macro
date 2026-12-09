import { describe, expect, test } from 'bun:test';
import type { MacroClient } from '../../utils/client';
import { Channel } from '../channels/channel';
import { AgentMailMessage } from './message';
import { AgentMailboxNamespace } from './namespace';
import { AgentMailQueued, QueuedSendInProgressError } from './queued';

describe('agentMailbox', () => {
  test('replies to a listed message under a stable key', async () => {
    const requests: unknown[] = [];
    const client = {
      email: {
        listAgentMailboxMessages: async () => ({
          data: {
            messages: [
              {
                id: 'm-1',
                from: 'person@example.com',
                to: ['ada@example.net'],
                cc: [],
                subject: 'Hello',
                direction: 'inbound',
              },
            ],
            nextCursor: null,
          },
        }),
        replyAgentMailboxMessage: async (request: unknown) => {
          requests.push(request);
          return { data: { status: 'sent', id: 'sent-1', threadId: 't-1' } };
        },
      },
    } as unknown as MacroClient;
    const mailbox = new AgentMailboxNamespace(client);

    const page = await mailbox.messages();
    const [message] = page.messages;
    const sent = await message?.reply({
      textBody: 'Thanks',
      idempotencyKey: 'key-1',
    });

    expect(await message?.subject()).toBe('Hello');
    expect(page.nextCursor).toBeUndefined();
    expect(requests).toEqual([
      {
        path: { message_id: 'm-1' },
        body: {
          idempotencyKey: 'key-1',
          textBody: 'Thanks',
        },
      },
    ]);
    if (sent?.status !== 'sent') throw new Error('not sent');
    expect(sent.message.id).toBe('sent-1');
    expect(await sent.message.threadId()).toBe('t-1');
  });

  test('a listed message loads its body when the body is read', async () => {
    let reads = 0;
    const listed = {
      id: 'm-1',
      from: 'person@example.com',
      to: ['ada@example.net'],
      cc: [],
      subject: 'Hello',
      direction: 'inbound',
      textBody: null,
    };
    const client = {
      email: {
        listAgentMailboxMessages: async () => ({
          data: { messages: [listed], nextCursor: null },
        }),
        readAgentMailboxMessage: async () => {
          reads += 1;
          return { data: { ...listed, textBody: 'The full body' } };
        },
      },
    } as unknown as MacroClient;

    const [message] = (await new AgentMailboxNamespace(client).messages())
      .messages;

    expect(await message?.subject()).toBe('Hello');
    expect(reads).toBe(0);
    expect(await message?.textBody()).toBe('The full body');
    expect(reads).toBe(1);
  });

  test('a send or reply without an idempotency key is refused before any request', async () => {
    const requests: unknown[] = [];
    const record = async (request: unknown) => {
      requests.push(request);
      return { data: { status: 'sent', id: 'sent-1', threadId: 't-1' } };
    };
    const client = {
      email: {
        sendAgentMailboxMessage: record,
        replyAgentMailboxMessage: record,
      },
    } as unknown as MacroClient;
    const mailbox = new AgentMailboxNamespace(client);
    // Code-mode programs are untyped: a missing key must fail, not mint one.
    const untyped = {
      to: ['a@example.com'],
      subject: 'Hi',
      textBody: 'x',
    } as unknown as Parameters<AgentMailboxNamespace['send']>[0];

    await expect(mailbox.send(untyped)).rejects.toThrow('idempotencyKey');
    await expect(
      AgentMailMessage.byId(client, 'm-1').reply({
        textBody: 'x',
      } as unknown as Parameters<AgentMailMessage['reply']>[0]),
    ).rejects.toThrow('idempotencyKey');
    expect(requests).toEqual([]);
  });

  test('a send passes its caller-chosen key, so a retry with it sends once', async () => {
    const requests: unknown[] = [];
    const client = {
      email: {
        sendAgentMailboxMessage: async (request: unknown) => {
          requests.push(request);
          return { data: { status: 'sent', id: 'sent-1', threadId: 't-1' } };
        },
      },
    } as unknown as MacroClient;
    const mailbox = new AgentMailboxNamespace(client);
    const options = {
      to: ['a@example.com'],
      subject: 'Hi',
      textBody: 'x',
      idempotencyKey: 'k-1',
    };

    await mailbox.send(options);
    await mailbox.send(options);

    expect(
      requests.map(
        (request) =>
          (request as { body: { idempotencyKey: string } }).body.idempotencyKey,
      ),
    ).toEqual(['k-1', 'k-1']);
  });

  test('a send key is derived from a stable purpose, so a re-run of a program reuses it', () => {
    const client = { email: {} } as unknown as MacroClient;
    const purpose = 'reply to m-1 for task t-9';

    const first = new AgentMailboxNamespace(client).sendKey(purpose);
    const rerun = new AgentMailboxNamespace(client).sendKey(purpose);
    const other = new AgentMailboxNamespace(client).sendKey(
      'reply to m-2 for task t-9',
    );

    expect(first).toBe(rerun);
    expect(first).not.toBe(other);
    expect(first).toMatch(
      /^[0-9a-f]{8}-[0-9a-f]{4}-5[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/,
    );
    expect(() => new AgentMailboxNamespace(client).sendKey(' ')).toThrow(
      'purpose',
    );
  });

  test('a send past a cap comes back queued, and the queued send is cancelled by its handle', async () => {
    const cancels: unknown[] = [];
    const client = {
      email: {
        sendAgentMailboxMessage: async () => ({
          data: {
            status: 'queued',
            id: 'queued-1',
            sendAt: '2026-12-02T11:00:00Z',
          },
        }),
        cancelAgentMailboxQueuedSend: async (request: unknown) => {
          cancels.push(request);
          return { data: undefined };
        },
      },
    } as unknown as MacroClient;
    const mailbox = new AgentMailboxNamespace(client);

    const result = await mailbox.send({
      to: ['a@example.com'],
      subject: 'Hi',
      textBody: 'x',
      idempotencyKey: 'k-1',
    });
    if (result.status !== 'queued') throw new Error('not queued');
    await mailbox.cancelQueued(result.queued);

    expect(result.queued.id).toBe('queued-1');
    expect(result.sendAt).toEqual(new Date('2026-12-02T11:00:00Z'));
    expect(cancels).toEqual([{ path: { queued_id: 'queued-1' } }]);
  });

  test('the send caps come back with dates', async () => {
    const client = {
      email: {
        getAgentMailboxSendCaps: async () => ({
          data: {
            hour: { used: 10, limit: 10, resetsAt: '2026-12-02T11:00:00Z' },
            day: { used: 0, limit: 40, resetsAt: null },
            queued: { count: 3, limit: 100 },
          },
        }),
      },
    } as unknown as MacroClient;

    expect(await new AgentMailboxNamespace(client).sendCaps()).toEqual({
      hour: {
        used: 10,
        limit: 10,
        resetsAt: new Date('2026-12-02T11:00:00Z'),
      },
      day: { used: 0, limit: 40, resetsAt: undefined },
      queued: { count: 3, limit: 100 },
    });
  });

  test('a queued send already being sent refuses to cancel with its own error', async () => {
    const client = {
      email: {
        cancelAgentMailboxQueuedSend: async () => ({
          data: undefined,
          error: {
            code: 'send_in_progress',
            message:
              'the queued send is being sent now and can no longer be cancelled',
          },
          response: new Response(null, { status: 409 }),
        }),
      },
    } as unknown as MacroClient;

    await expect(
      AgentMailQueued.byId(client, 'queued-1').cancel(),
    ).rejects.toBeInstanceOf(QueuedSendInProgressError);
  });

  test('snapshots a message for a channel and reads the snapshot back', async () => {
    const requests: unknown[] = [];
    const client = {
      email: {
        createAgentMailSnapshot: async (request: unknown) => {
          requests.push(request);
          return { data: { snapshotId: 'snap-1' } };
        },
        getAgentMailSnapshot: async (request: unknown) => {
          requests.push(request);
          return {
            data: {
              snapshotId: 'snap-1',
              agentUserId: 'macro|ada@agents.example.com',
              channelId: 'channel-1',
              messageId: 'm-1',
              subject: 'Quarterly numbers',
              from: 'sender@example.com',
              to: ['ada@example.net'],
              date: null,
              excerpt: 'The numbers are in.',
              attachmentCount: 2,
              createdAt: '2026-12-03T10:00:00Z',
            },
          };
        },
      },
    } as unknown as MacroClient;
    const channel = Channel.byId(client, 'channel-1');

    const snapshot = await AgentMailMessage.byId(client, 'm-1').snapshotFor(
      channel,
    );

    expect(snapshot.id).toBe('snap-1');
    expect(await snapshot.excerpt()).toBe('The numbers are in.');
    expect(await snapshot.date()).toBeUndefined();
    expect(requests).toEqual([
      { body: { messageId: 'm-1', channelId: 'channel-1' } },
      { path: { snapshotId: 'snap-1' } },
    ]);
  });
});
