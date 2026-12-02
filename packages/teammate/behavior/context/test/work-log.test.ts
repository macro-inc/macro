import { expect, test } from 'bun:test';
import { writeWorkLog } from '../work-log.ts';

const row = {
  id: '00000000-0000-4000-8000-000000000001',
  kind: 'tests',
  summary: '3 passed, 0 failed',
  detail: { sha: 'abc' },
} as const;
const relay = async () => ({ url: 'http://relay.test/', token: 'capability' });

test('a row is posted to the work log through the relay with its capability, and a refusal or a failure is a value', async () => {
  const sent: Request[] = [];
  const written = await writeWorkLog(
    relay,
    async (request) => {
      sent.push(request);
      return new Response('{}');
    },
    row
  );
  expect(written).toBe('written');
  const [request] = sent;
  expect(request?.url).toBe('http://relay.test/brain/teammate/work-log');
  expect(request?.headers.get('authorization')).toBe('Bearer capability');
  expect(await request?.json()).toEqual({ ...row, entities: [] });

  expect(
    await writeWorkLog(
      relay,
      async () => new Response('no', { status: 400 }),
      row
    )
  ).toBe('refused');
  expect(
    await writeWorkLog(
      relay,
      async () => {
        throw new Error('down');
      },
      row
    )
  ).toBe('refused');
});
