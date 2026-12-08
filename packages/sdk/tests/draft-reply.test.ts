import { expect, test } from 'bun:test';
import { createClient } from '../generated/email/client';
import { Sdk } from '../generated/email/sdk.gen';
import type {
  DraftReplyData,
  DraftReplyResponse,
} from '../generated/email/types.gen';

// This web-only endpoint remains excluded from the entity SDK. Its generated
// client must preserve omitted bodies and accept responses from older services.
const cases: Array<{
  name: string;
  body: DraftReplyData['body'];
  serializedBody: string;
  response: DraftReplyResponse;
}> = [
  {
    name: 'legacy bodyless request and response',
    body: undefined,
    serializedBody: '',
    response: { outcome: 'created', draft_id: 'draft' },
  },
  {
    name: 'empty instruction lets the writer decide',
    body: { instruction: '' },
    serializedBody: '{"instruction":""}',
    response: { outcome: 'created', draft_id: 'draft' },
  },
  {
    name: 'rewrite instruction and current text survive serialization',
    body: {
      instruction: 'Make it shorter',
      current_draft: 'Current unsaved text',
    },
    serializedBody:
      '{"instruction":"Make it shorter","current_draft":"Current unsaved text"}',
    response: { outcome: 'rewritten', text: 'Shorter reply' },
  },
];

test.each(cases)('$name', async ({ body, serializedBody, response }) => {
  const requests: Request[] = [];
  const transport = (async (input, init) => {
    requests.push(input instanceof Request ? input : new Request(input, init));
    return Response.json(response);
  }) as typeof fetch;
  const sdk = new Sdk({
    client: createClient({
      baseUrl: 'https://email.example.test',
      fetch: transport,
      throwOnError: true,
    }),
  });

  const result = await sdk.draftReply({ path: { thread_id: 'thread' }, body });

  expect(requests).toHaveLength(1);
  expect(requests[0].method).toBe('POST');
  expect(requests[0].url).toBe(
    'https://email.example.test/email/threads/thread/draft-reply',
  );
  expect(await requests[0].text()).toBe(serializedBody);
  expect(result.data).toEqual(response);
});
