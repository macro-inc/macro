import { describe, expect, test } from 'bun:test';
import { MacroApiError } from '../../utils';
import type { MacroClient } from '../../utils/client';
import { EmailAttachment } from './attachment';
import { EmailMessage } from './message';

const busy = () => ({
  error: { message: 'The email provider is busy; try again shortly' },
  response: new Response(null, {
    status: 429,
    headers: { 'Retry-After': '1' },
  }),
});

describe('EmailAttachment.toDocument', () => {
  test('converts three at once and queues the rest in call order', async () => {
    let inFlight = 0;
    let mostInFlight = 0;
    const started: string[] = [];
    const client = {
      email: {
        getAttachmentDocumentId: async ({ path }: { path: { id: string } }) => {
          started.push(path.id);
          inFlight += 1;
          mostInFlight = Math.max(mostInFlight, inFlight);
          await Promise.resolve();
          await Promise.resolve();
          inFlight -= 1;
          return { data: { document_id: `document-of-${path.id}` } };
        },
      },
    } as unknown as MacroClient;
    const ids = ['a', 'b', 'c', 'd', 'e', 'f', 'g'];

    const documents = await Promise.all(
      ids.map((id) => EmailAttachment.byId(client, id).toDocument()),
    );

    expect(mostInFlight).toBe(3);
    expect(started).toEqual(ids);
    expect(documents.map((document) => document.id)).toEqual(
      ids.map((id) => `document-of-${id}`),
    );
  });

  test('throws a refusal from a busy mailbox without trying again', async () => {
    let calls = 0;
    const client = {
      email: {
        getAttachmentDocumentId: async () => {
          calls += 1;
          return busy();
        },
      },
    } as unknown as MacroClient;

    const error = await EmailAttachment.byId(client, 'report')
      .toDocument()
      .catch((caught: unknown) => caught);

    expect(error).toBeInstanceOf(MacroApiError);
    expect((error as MacroApiError).status).toBe(429);
    expect(calls).toBe(1);
  });
});

describe('EmailMessage.forwardDraft', () => {
  test('converts a few attachments at a time, not all at once', async () => {
    let inFlight = 0;
    let mostInFlight = 0;
    const attachments = ['a', 'b', 'c', 'd', 'e', 'f'].map((id) => ({
      db_id: id,
    }));
    const client = {
      email: {
        getMessage: async () => ({
          data: {
            db_id: 'message',
            link_id: 'work-link',
            thread_db_id: 'thread',
            subject: 'Files',
            from: { email: 'grace@example.com' },
            to: [],
            cc: [],
            bcc: [],
            labels: [],
            internal_date_ts: '2026-11-02T09:30:00Z',
            body_parsed: 'Files attached.',
          },
        }),
        getThread: async () => ({
          data: { thread: { messages: [{ db_id: 'message', attachments }] } },
        }),
        listLinks: async () => ({
          data: {
            links: [{ id: 'work-link', email_address: 'ada@work.example' }],
          },
        }),
        getAttachmentDocumentId: async ({ path }: { path: { id: string } }) => {
          inFlight += 1;
          mostInFlight = Math.max(mostInFlight, inFlight);
          await Promise.resolve();
          await Promise.resolve();
          inFlight -= 1;
          return { data: { document_id: `document-of-${path.id}` } };
        },
      },
    } as unknown as MacroClient;

    const draft = await EmailMessage.byId(client, 'message').forwardDraft({
      to: [{ email: 'alan@example.com' }],
      body: 'FYI',
    });

    expect(mostInFlight).toBe(3);
    expect(draft.attachments).toEqual(
      attachments.map((attachment) => ({
        documentId: `document-of-${attachment.db_id}`,
      })),
    );
  });
});
