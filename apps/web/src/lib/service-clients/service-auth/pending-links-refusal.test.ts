import { describe, expect, test } from 'vitest';
import {
  findTooManyPendingLinks,
  readTooManyPendingLinks,
} from './pending-links-refusal';

function refusal(body: string) {
  return new Response(body, {
    status: 429,
    headers: { 'Content-Type': 'application/json' },
  });
}

describe('pending connect refusal', () => {
  test('carries when a new connect can start', async () => {
    const error = await readTooManyPendingLinks(
      refusal(
        JSON.stringify({
          message: 'too many in progress links',
          retry_at: '2026-11-30T16:12:00Z',
        })
      )
    );

    expect(findTooManyPendingLinks([error])).toEqual({
      retryAt: new Date('2026-11-30T16:12:00Z'),
    });
  });

  test.each([
    'too many in progress links',
    JSON.stringify({ message: 'too many in progress links' }),
    JSON.stringify({ retry_at: 'soon' }),
  ])(
    'still refuses without a time when the body has none: %s',
    async (body) => {
      const error = await readTooManyPendingLinks(refusal(body));

      expect(findTooManyPendingLinks([error])).toEqual({ retryAt: undefined });
    }
  );

  test('finds nothing in other failures', () => {
    expect(
      findTooManyPendingLinks([{ code: 'PAYMENT_REQUIRED' }])
    ).toBeUndefined();
  });
});
