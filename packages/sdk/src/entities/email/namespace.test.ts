import { describe, expect, test } from 'bun:test';
import { MacroClient } from '../../utils/client';
import { Document } from '../documents/document';
import { EmailDraft } from './draft';
import { Label } from './label';
import { Link } from './link';
import { EmailMessage } from './message';
import { EmailNamespace } from './namespace';
import { EmailThread } from './thread';

describe('email.sendConfirmed', () => {
  test('sends what the SendEmail tool takes, with the quoted approval', async () => {
    const requests: unknown[] = [];
    const client = {
      email: {
        listLinks: async () => ({
          data: {
            links: [{ id: 'work-link', email_address: 'ada@work.example' }],
          },
        }),
      },
      cognition: {
        sendConfirmedEmail: async ({ body }: { body: unknown }) => {
          requests.push(body);
          return {
            data: {
              sent: { message_id: 'sent-message', thread_id: 'sent-thread' },
            },
          };
        },
      },
    } as unknown as MacroClient;
    const workInbox = Link.byId(client, 'work-link');

    const sent = await new EmailNamespace(client).sendConfirmed({
      to: [{ email: 'grace@example.com', name: 'Grace' }],
      cc: [{ email: 'alan@example.com' }],
      subject: 'Re: Q3 numbers',
      body: 'Here are the **final** numbers.',
      from: workInbox,
      replyingTo: EmailMessage.byId(client, 'their-message'),
      attachments: [Document.byId(client, 'q3-report')],
      includeSignature: false,
      userConfirmation: 'yes, send it',
    });

    expect(requests).toEqual([
      {
        subject: 'Re: Q3 numbers',
        body: 'Here are the **final** numbers.',
        to: [{ email: 'grace@example.com', name: 'Grace' }],
        cc: [{ email: 'alan@example.com' }],
        bcc: undefined,
        from: 'ada@work.example',
        replyingToId: 'their-message',
        includeSignature: false,
        attachments: [{ documentId: 'q3-report' }],
        userConfirmation: 'yes, send it',
      },
    ]);
    expect(sent.message.id).toBe('sent-message');
    expect(sent.thread.id).toBe('sent-thread');
  });

  test('a send that reports no sent message fails instead of returning handles', async () => {
    const client = {
      cognition: {
        sendConfirmedEmail: async () => ({ data: 'userEdited' }),
      },
    } as unknown as MacroClient;

    await expect(
      new EmailNamespace(client).sendConfirmed({
        to: [{ email: 'grace@example.com' }],
        subject: 'Hello',
        body: 'Hi Grace.',
        userConfirmation: 'send it',
      }),
    ).rejects.toThrow('did not report a sent message');
  });
});

describe('EmailMessage.forwardConfirmed', () => {
  test('quotes the message, attaches its files and sends from its inbox', async () => {
    const requests: unknown[] = [];
    const client = {
      email: {
        getMessage: async () => ({
          data: {
            db_id: 'their-message',
            link_id: 'work-link',
            thread_db_id: 'their-thread',
            subject: 'Q3 numbers',
            from: { email: 'grace@example.com', name: 'Grace' },
            to: [{ email: 'ada@work.example' }],
            cc: [],
            bcc: [],
            labels: [],
            internal_date_ts: '2026-11-02T09:30:00Z',
            body_parsed: 'Numbers attached.\n\n*Final* figures, v1.2',
          },
        }),
        getThread: async () => ({
          data: {
            thread: {
              messages: [
                { db_id: 'other-message', attachments: [{ db_id: 'logo' }] },
                { db_id: 'their-message', attachments: [{ db_id: 'q3-xlsx' }] },
              ],
            },
          },
        }),
        getAttachmentDocumentId: async ({
          path,
        }: {
          path: { id: string };
        }) => ({ data: { document_id: `document-of-${path.id}` } }),
        listLinks: async () => ({
          data: {
            links: [{ id: 'work-link', email_address: 'ada@work.example' }],
          },
        }),
      },
      cognition: {
        sendConfirmedEmail: async ({ body }: { body: unknown }) => {
          requests.push(body);
          return {
            data: {
              sent: { message_id: 'forward', thread_id: 'forward-thread' },
            },
          };
        },
      },
    } as unknown as MacroClient;

    const sent = await EmailMessage.byId(
      client,
      'their-message',
    ).forwardConfirmed({
      to: [{ email: 'alan@example.com' }],
      body: 'FYI, see below.',
      userConfirmation: 'yes, forward it to Alan',
    });

    expect(requests).toEqual([
      {
        subject: 'Fwd: Q3 numbers',
        body: [
          'FYI, see below.',
          [
            '\\-\\-\\-\\-\\-\\-\\-\\-\\-\\- Forwarded message \\-\\-\\-\\-\\-\\-\\-\\-\\-\\-',
            'From: Grace \\<grace@example\\.com\\>',
            'Date: Mon, 02 Nov 2026 09:30:00 GMT',
            'Subject: Q3 numbers',
            'To: ada@work\\.example \\<ada@work\\.example\\>',
          ].join('\n\n'),
          '> Numbers attached\\.\n>\n> \\*Final\\* figures, v1\\.2',
        ].join('\n\n'),
        to: [{ email: 'alan@example.com' }],
        cc: undefined,
        bcc: undefined,
        from: 'ada@work.example',
        includeSignature: undefined,
        attachments: [{ documentId: 'document-of-q3-xlsx' }],
        userConfirmation: 'yes, forward it to Alan',
      },
    ]);
    expect(sent.message.id).toBe('forward');
  });
});

describe('EmailDraft.send', () => {
  test('hands the saved draft to the scheduled sender with the quoted approval', async () => {
    const requests: Array<{
      headers: Record<string, string>;
      body: { send_time: string; user_confirmation?: string };
    }> = [];
    const client = {
      email: {
        getMessage: async () => ({
          data: { db_id: 'draft', link_id: 'work-link', draft_generation: 3 },
        }),
        upsertScheduledMessage: async (request: (typeof requests)[number]) => {
          requests.push(request);
          return { data: {} };
        },
      },
    } as unknown as MacroClient;
    const before = Date.now();

    await EmailDraft.byId(client, 'draft').send({
      userConfirmation: 'send it',
    });

    expect(requests).toHaveLength(1);
    const [request] = requests;
    expect(request.headers).toEqual({ 'X-Email-Link-Id': 'work-link' });
    expect(request.body.user_confirmation).toBe('send it');
    expect(Date.parse(request.body.send_time)).toBeGreaterThan(before);
  });
});

describe('email labels', () => {
  test('creates a label in the inbox it is given, else the primary', async () => {
    const requests: Array<{
      body: { label_name: string };
      headers?: Record<string, string>;
    }> = [];
    const deletes: Array<{ headers?: Record<string, string> }> = [];
    const client = {
      email: {
        createLabel: async (request: (typeof requests)[number]) => {
          requests.push(request);
          const linkId = request.headers?.['X-Email-Link-Id'] ?? 'primary-link';
          return {
            data: {
              label: { id: `label-${requests.length}`, link_id: linkId },
            },
          };
        },
        deleteLabel: async (request: (typeof deletes)[number]) => {
          deletes.push(request);
          return { data: {} };
        },
      },
    } as unknown as MacroClient;
    const email = new EmailNamespace(client);

    const inWork = await email.createLabel(
      'Receipts',
      Link.byId(client, 'work-link'),
    );
    const inPrimary = await email.createLabel('Receipts');
    await inWork.delete();

    expect(requests).toEqual([
      {
        body: { label_name: 'Receipts' },
        headers: { 'X-Email-Link-Id': 'work-link' },
      },
      { body: { label_name: 'Receipts' }, headers: undefined },
    ]);
    expect(inWork.id).toBe('label-1');
    expect(inPrimary.id).toBe('label-2');
    expect(deletes.map((request) => request.headers)).toEqual([
      { 'X-Email-Link-Id': 'work-link' },
    ]);
  });

  test('deletes a label from its own inbox, and an unlisted one from the primary', async () => {
    const deletes: Array<{
      path: { id: string };
      headers?: Record<string, string>;
    }> = [];
    const client = {
      email: {
        listLabels: async () => ({
          data: {
            labels: [
              { id: 'primary-label', linkId: 'primary-link' },
              { id: 'work-label', linkId: 'work-link' },
            ],
          },
        }),
        deleteLabel: async (request: (typeof deletes)[number]) => {
          deletes.push(request);
          return { data: {} };
        },
      },
    } as unknown as MacroClient;

    const email = new EmailNamespace(client);

    await email.deleteLabel(Label.byId(client, 'work-label'));
    await email.deleteLabel(Label.byId(client, 'label-being-deleted'));

    expect(deletes).toEqual([
      {
        path: { id: 'work-label' },
        headers: { 'X-Email-Link-Id': 'work-link' },
      },
      { path: { id: 'label-being-deleted' }, headers: undefined },
    ]);
  });
});

describe('EmailMessage.attachments', () => {
  test('reads a thread once for all of its messages', async () => {
    let threadReads = 0;
    const client = {
      email: {
        getMessage: async ({ path }: { path: { id: string } }) => ({
          data: { db_id: path.id, thread_db_id: 'thread-1' },
        }),
        getThread: async () => {
          threadReads++;
          return {
            data: {
              thread: {
                messages: [
                  { db_id: 'first', attachments: [{ db_id: 'logo' }] },
                  { db_id: 'second', attachments: [{ db_id: 'q3-xlsx' }] },
                ],
              },
            },
          };
        },
      },
    } as unknown as MacroClient;

    const [first, second] = await Promise.all(
      ['first', 'second'].map((id) =>
        EmailMessage.byId(client, id).attachments(),
      ),
    );

    expect(first.map((a) => a.id)).toEqual(['logo']);
    expect(second.map((a) => a.id)).toEqual(['q3-xlsx']);
    expect(threadReads).toBe(1);
  });

  test('reads the thread again for a message that arrived since', async () => {
    const reads = [
      [{ db_id: 'first', attachments: [] }],
      [
        { db_id: 'first', attachments: [] },
        { db_id: 'newer', attachments: [{ db_id: 'invoice' }] },
      ],
    ];
    let threadReads = 0;
    const client = {
      email: {
        getMessage: async ({ path }: { path: { id: string } }) => ({
          data: { db_id: path.id, thread_db_id: 'thread-1' },
        }),
        getThread: async () => ({
          data: { thread: { messages: reads[threadReads++] } },
        }),
      },
    } as unknown as MacroClient;

    await EmailMessage.byId(client, 'first').attachments();
    const newer = await EmailMessage.byId(client, 'newer').attachments();

    expect(newer.map((a) => a.id)).toEqual(['invoice']);
    expect(threadReads).toBe(2);
  });

  test("reads an unsent draft's attachments fresh each time", async () => {
    const reads = [
      [{ db_id: 'draft', is_draft: true, is_sent: false, attachments: [] }],
      [
        {
          db_id: 'draft',
          is_draft: true,
          is_sent: false,
          attachments: [{ db_id: 'added' }],
        },
      ],
    ];
    let threadReads = 0;
    const client = {
      email: {
        getMessage: async ({ path }: { path: { id: string } }) => ({
          data: { db_id: path.id, thread_db_id: 'thread-1' },
        }),
        getThread: async () => ({
          data: { thread: { messages: reads[threadReads++] } },
        }),
      },
    } as unknown as MacroClient;
    const draft = EmailMessage.byId(client, 'draft');

    expect(await draft.attachments()).toEqual([]);
    expect((await draft.attachments()).map((a) => a.id)).toEqual(['added']);
  });
});

describe('read receipt history', () => {
  const openedAt = '2026-12-13T17:35:00Z';
  const event = {
    id: 'open-1',
    message_id: 'sent-message',
    observed_at: openedAt,
    device: 'phone',
    source: 'macro',
    reader_name: 'Reader Example',
    user_id: 'reader-uuid',
  };

  test('paginates message history, maps handles and stops at maxItems before another request', async () => {
    const queries: URLSearchParams[] = [];
    const server = Bun.serve({
      port: 0,
      hostname: '127.0.0.1',
      fetch: (request) => {
        const url = new URL(request.url);
        if (
          url.pathname !==
          '/email/threads/sent-thread/read-receipts/sent-message'
        )
          return new Response(null, { status: 404 });
        queries.push(url.searchParams);
        const second = url.searchParams.has('before_id');
        return Response.json({
          events: [
            second
              ? {
                  ...event,
                  id: 'open-0',
                  reader_name: null,
                  user_id: null,
                  device: 'unknown',
                  source: 'proxy',
                }
              : event,
          ],
          next_cursor: second ? null : { observed_at: openedAt, id: 'open-1' },
        });
      },
    });
    try {
      const client = new MacroClient({
        auth: { type: 'user', apiKey: 'mak_test' },
        hosts: { email: `http://127.0.0.1:${server.port}` },
      });
      const thread = EmailThread.byId(client, 'sent-thread');
      const message = EmailMessage.byId(client, 'sent-message');
      const limited = await Array.fromAsync(
        thread.readReceiptEvents(message, { maxItems: 1 }),
      );
      expect(limited).toHaveLength(1);
      expect(queries).toHaveLength(1);
      const all = await Array.fromAsync(thread.readReceiptEvents(message));
      expect(
        all.map((open) => ({
          message: open.message.id,
          openedAt: open.openedAt,
          readerName: open.readerName,
          device: open.device,
          source: open.source,
        })),
      ).toEqual([
        {
          message: 'sent-message',
          openedAt,
          readerName: 'Reader Example',
          device: 'phone',
          source: 'macro',
        },
        {
          message: 'sent-message',
          openedAt,
          readerName: undefined,
          device: 'unknown',
          source: 'proxy',
        },
      ]);
      expect(queries[2]?.get('before_at')).toBe(openedAt);
      expect(queries[2]?.get('before_id')).toBe('open-1');
    } finally {
      server.stop(true);
    }
  });

  test('preserves explicit inbox scope and exposes a refusal on a later recent-history page', async () => {
    const queries: URLSearchParams[] = [];
    const server = Bun.serve({
      port: 0,
      hostname: '127.0.0.1',
      fetch: (request) => {
        const url = new URL(request.url);
        if (url.pathname !== '/email/read-receipts')
          return new Response(null, { status: 404 });
        queries.push(url.searchParams);
        if (url.searchParams.has('before_id'))
          return Response.json({ message: 'access revoked' }, { status: 403 });
        const empty = url.searchParams.get('inbox_ids') === '';
        return Response.json({
          events: empty
            ? []
            : [{ event, thread_id: 'sent-thread', link_id: 'sent-inbox' }],
          next_cursor: empty ? null : { observed_at: openedAt, id: 'open-1' },
        });
      },
    });
    try {
      const client = new MacroClient({
        auth: { type: 'user', apiKey: 'mak_test' },
        hosts: { email: `http://127.0.0.1:${server.port}` },
      });
      const email = new EmailNamespace(client);
      expect(
        await Array.fromAsync(email.recentReadReceipts({ inboxes: [] })),
      ).toEqual([]);
      expect(queries[0]?.get('inbox_ids')).toBe('');
      const items = email.recentReadReceipts({
        inboxes: [Link.byId(client, 'sent-inbox')],
      });
      const first = await items.next();
      expect(first.done).toBe(false);
      expect(first.value?.thread).toBeInstanceOf(EmailThread);
      expect(first.value?.thread.id).toBe('sent-thread');
      expect(first.value?.message).toBeInstanceOf(EmailMessage);
      expect(first.value?.inbox).toBeInstanceOf(Link);
      expect(first.value?.inbox.id).toBe('sent-inbox');
      await expect(items.next()).rejects.toMatchObject({ status: 403 });
      expect(queries.slice(1).map((q) => q.get('inbox_ids'))).toEqual([
        'sent-inbox',
        'sent-inbox',
      ]);
      expect(queries[2]?.get('before_at')).toBe(openedAt);
      expect(queries[2]?.get('before_id')).toBe('open-1');
    } finally {
      server.stop(true);
    }
  });
});
