import { describe, expect, test } from 'bun:test';
import type { AlertChannel } from '../src/channel';
import { serialSummaries } from '../src/summary';

describe('serialSummaries', () => {
  test('a summary whose record write failed is edited, not posted twice', async () => {
    const calls: string[] = [];
    const channel: AlertChannel = {
      post: async () => {
        calls.push('post');
        return 'message-1';
      },
      reply: async () => {},
      react: async () => {},
      edit: async (messageId) => {
        calls.push(`edit ${messageId}`);
      },
    };
    const summaries = serialSummaries(
      channel,
      () => ({
        get: async () => undefined,
        put: async () => {
          throw new Error('storage unavailable');
        },
      }),
      () => new Date('2026-12-04T11:42:00Z')
    );
    const bundle = {
      Type: 'AlertBundle' as const,
      ServiceID: 'b4b2c1a6-0000-4000-8000-000000000002',
      ServiceName: 'Notify',
      Count: 28,
      GoAlertURL: 'https://oncall.macro-internal.com/services/notify/alerts',
    };

    expect(await summaries.upsert(bundle)).toBe('summary_posted');
    expect(await summaries.upsert({ ...bundle, Count: 29 })).toBe(
      'summary_edited'
    );
    expect(calls).toEqual(['post', 'edit message-1']);
  });
});
