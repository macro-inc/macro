import { afterEach, expect, mock, spyOn, test } from 'bun:test';
import type {
  ParsedMessage,
  TransferDraftResponse,
} from '../generated/email/types.gen';
import { Macro } from '../src/macro';

afterEach(() => mock.restore());

const message: ParsedMessage = {
  db_id: '0198a4cc-e138-7670-a308-a6b766602700',
  link_id: '0198a4cc-e138-7670-a308-a6b766602701',
  thread_db_id: '0198a4cc-e138-7670-a308-a6b766602702',
  draft_generation: 2,
  bcc: [],
  cc: [],
  to: [],
  labels: [],
};
const transferred: TransferDraftResponse = {
  message_id: '0198a4cc-e138-7670-a308-a6b766602703',
  thread_id: '0198a4cc-e138-7670-a308-a6b766602704',
  source_id: message.db_id,
  source_thread_id: message.thread_db_id,
  attachments: [],
};

for (const action of [
  'attachment completion',
  'draft transfer',
  'stale draft transfer',
] as const) {
  test(`${action} uses the draft's secondary inbox instead of the primary inbox`, async () => {
    const requests: Request[] = [];
    const fetchMock = Object.assign(
      async (input: Parameters<typeof fetch>[0]) => {
        const request = input instanceof Request ? input : new Request(input);
        requests.push(request);
        if (request.method === 'GET') return Response.json(message);
        if (request.headers.get('X-Email-Link-Id') !== message.link_id) {
          return new Response('Draft is not in the primary inbox', {
            status: 403,
          });
        }
        return action !== 'attachment completion'
          ? Response.json(transferred)
          : new Response(null, { status: 204 });
      },
      { preconnect: globalThis.fetch.preconnect },
    );
    spyOn(globalThis, 'fetch').mockImplementation(fetchMock);
    const macro = new Macro({
      auth: { type: 'user', apiKey: 'mak_test' },
      hosts: { email: 'https://email.example.test' },
    });
    const draft = macro.email.message(message.db_id);
    if (action !== 'attachment completion') {
      const request = {
        operation_id: '0198a4cc-e138-7670-a308-a6b766602705',
        destination_link_id: '0198a4cc-e138-7670-a308-a6b766602706',
        ...(action === 'stale draft transfer' ? { draft_generation: 0 } : {}),
      };
      expect(await draft.transferDraft(request)).toEqual(transferred);
      expect(await requests[1].json()).toEqual({
        ...request,
        draft_generation: action === 'stale draft transfer' ? 0 : 2,
      });
    } else {
      await draft.completeDraftAttachment(
        '0198a4cc-e138-7670-a308-a6b766602707',
      );
      expect(new URL(requests[1].url).pathname).toEndWith(
        '/attachments/0198a4cc-e138-7670-a308-a6b766602707/complete',
      );
    }
    expect(requests).toHaveLength(2);
    expect(requests[1].method).toBe('POST');
    expect(requests[1].headers.get('X-Email-Link-Id')).toBe(message.link_id);
    expect(new URL(requests[1].url).pathname).toStartWith(
      `/email/drafts/${message.db_id}/`,
    );
  });
}

test('an upload keeps its captured generation after Send and Undo restore a newer draft', async () => {
  let generation = 2;
  const writes: Request[] = [];
  spyOn(globalThis, 'fetch').mockImplementation(
    Object.assign(
      async (input: RequestInfo | URL) => {
        const request = input instanceof Request ? input : new Request(input);
        if (request.method === 'GET')
          return Response.json({ ...message, draft_generation: generation });
        writes.push(request);
        if (new URL(request.url).pathname.endsWith('/attachments'))
          return Response.json({
            attachment_id: 'attachment',
            upload_url: 'https://upload.example.test',
            content_type: 'text/plain',
          });
        return Response.json(
          { error: 'Draft generation conflict' },
          { status: 409 },
        );
      },
      { preconnect: globalThis.fetch.preconnect },
    ),
  );
  const macro = new Macro({
    auth: { type: 'user', apiKey: 'mak_test' },
    hosts: { email: 'https://email.example.test' },
  });
  const draft = macro.email.draftById(message.db_id);
  const upload = await draft.addAttachment({
    fileName: 'note.txt',
    sha: 'sha',
    size: 5,
  });
  generation = 4;
  await expect(upload.attachment.complete()).rejects.toThrow();
  await expect(upload.attachment.remove()).rejects.toThrow();
  expect(writes).toHaveLength(3);
  expect(
    writes.every(
      (request) =>
        new URL(request.url).searchParams.get('draft_generation') === '2',
    ),
  ).toBe(true);
  expect(upload.attachment.toJSON().draftGeneration).toBe(2);
});

for (const synchronized of [true, false]) {
  test(`label rename uses its own inbox and reports synchronized=${synchronized}`, async () => {
    const requests: Request[] = [];
    let name = 'Before';
    spyOn(globalThis, 'fetch').mockImplementation(
      Object.assign(
        async (input: RequestInfo | URL) => {
          const request = input instanceof Request ? input : new Request(input);
          requests.push(request);
          if (request.method === 'GET')
            return Response.json({
              labels: [{ id: 'label', linkId: 'secondary', name }],
            });
          expect(request.headers.get('X-Email-Link-Id')).toBe('secondary');
          expect(await request.json()).toEqual({ label_name: 'After' });
          name = synchronized ? 'After' : 'Before';
          return Response.json({ synchronized });
        },
        { preconnect: globalThis.fetch.preconnect },
      ),
    );
    const macro = new Macro({
      auth: { type: 'user', apiKey: 'mak_test' },
      hosts: { email: 'https://email.example.test' },
    });
    const label = macro.email.label('label');
    expect(await label.name()).toBe('Before');
    expect(await label.rename('After')).toEqual({ synchronized });
    expect(await label.name()).toBe(name);
    expect(requests.map((request) => request.method)).toEqual([
      'GET',
      'PATCH',
      'GET',
    ]);
    expect(new URL(requests[1].url).pathname).toBe('/email/labels/label');
  });
}
