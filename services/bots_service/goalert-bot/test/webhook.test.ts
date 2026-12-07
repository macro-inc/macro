import { describe, expect, test } from 'bun:test';
import type { RichMessage } from '../../../../packages/sdk/src/mentions';
import type { AlertChannel } from '../src/channel';
import type { GoAlertApi } from '../src/goalert-api';
import { createApp } from '../src/index';
import { type AlertStore, createMemoryAlertStore } from '../src/store';
import { createMemorySummaries } from '../src/summary';

type ChannelCall =
  | { kind: 'post'; body: RichMessage }
  | { kind: 'reply'; messageId: string; body: RichMessage }
  | { kind: 'react'; messageId: string; emoji: string }
  | { kind: 'edit'; messageId: string; body: RichMessage };

/** Records every channel call; posts get ids `message-1`, `message-2`, … */
function fakeChannel(): AlertChannel & { calls: ChannelCall[] } {
  const calls: ChannelCall[] = [];
  return {
    calls,
    post: async (body) => {
      calls.push({ kind: 'post', body });
      return `message-${calls.filter((call) => call.kind === 'post').length}`;
    },
    reply: async (messageId, body) => {
      calls.push({ kind: 'reply', messageId, body });
    },
    react: async (messageId, emoji) => {
      calls.push({ kind: 'react', messageId, emoji });
    },
    edit: async (messageId, body) => {
      calls.push({ kind: 'edit', messageId, body });
    },
  };
}

const NOW = new Date('2026-12-04T11:42:00Z');

/** GoAlert lookups a test does not expect; a call fails the test. */
const NO_GOALERT: GoAlertApi = {
  unacknowledgedAlerts: async () => {
    throw new Error('unexpected GoAlert lookup');
  },
};

function makeApp(
  channel: AlertChannel,
  store: AlertStore,
  goalert: GoAlertApi = NO_GOALERT,
  clock: () => Date = () => NOW
) {
  return createApp({
    webhookSecret: 'test-secret',
    channel,
    store,
    summaries: createMemorySummaries(channel, clock),
    goalert,
    clock,
  });
}

/** Work each request deferred past its response (`waitUntil`). */
const deferred: Promise<unknown>[] = [];

function postWebhook(
  app: ReturnType<typeof makeApp>,
  body: unknown,
  secret = 'test-secret'
) {
  return app.request(
    `/goalert/${secret}`,
    {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: typeof body === 'string' ? body : JSON.stringify(body),
    },
    {},
    {
      waitUntil: (task: Promise<unknown>) => {
        deferred.push(task);
      },
      passThroughOnException: () => {},
      props: {},
    }
  );
}

const HERE_TAG = '<m-group-mention>{"groupAlias":"here"}</m-group-mention>';

const PAGE_ALERT = {
  AppName: 'GoAlert',
  Type: 'Alert',
  AlertID: 127,
  Summary: 'macro-db-prod CPU high',
  Details: '| severity | critical |\n| description | CPU at 92%. |',
  ServiceID: 'b4b2c1a6-0000-4000-8000-000000000001',
  ServiceName: 'Grafana critical',
  Meta: {},
  GoAlertURL: 'https://oncall.macro-internal.com/alerts/127',
};

const PAGE_POST = {
  page: true,
  headline: '🚨 **PAGE** · **macro-db-prod CPU high**',
  lines: [
    '🔴 critical',
    'CPU at 92%.',
    '[Acknowledge](https://oncall.macro-internal.com/alerts/127)',
  ],
};

function statusFor(alertId: number, logEntry: string) {
  return {
    AppName: 'GoAlert',
    Type: 'AlertStatus',
    AlertID: alertId,
    Summary: 'macro-db-prod CPU high',
    ServiceID: 'b4b2c1a6-0000-4000-8000-000000000001',
    ServiceName: 'Grafana critical',
    LogEntry: logEntry,
    GoAlertURL: `https://oncall.macro-internal.com/alerts/${alertId}`,
  };
}

describe('goalert-bot webhook', () => {
  test('health check', async () => {
    const app = makeApp(fakeChannel(), createMemoryAlertStore());
    const res = await app.request('/health');
    expect(res.status).toBe(200);
    expect(await res.json()).toEqual({ ok: true });
  });

  test('rejects a wrong secret without posting', async () => {
    const channel = fakeChannel();
    const app = makeApp(channel, createMemoryAlertStore());
    const res = await postWebhook(app, PAGE_ALERT, 'wrong-secret');
    expect(res.status).toBe(401);
    expect(channel.calls).toEqual([]);
  });

  test('rejects invalid JSON', async () => {
    const channel = fakeChannel();
    const app = makeApp(channel, createMemoryAlertStore());
    const res = await postWebhook(app, 'not json{');
    expect(res.status).toBe(400);
    expect(channel.calls).toEqual([]);
  });

  test('acknowledges and ignores unrecognized payloads', async () => {
    const channel = fakeChannel();
    const app = makeApp(channel, createMemoryAlertStore());
    const res = await postWebhook(app, { Type: 'SomethingNew' });
    expect(res.status).toBe(200);
    expect(await res.json()).toEqual({ ok: true, ignored: true });
    expect(channel.calls).toEqual([]);
  });

  test('new alert is posted and stored', async () => {
    const channel = fakeChannel();
    const store = createMemoryAlertStore();
    const res = await postWebhook(makeApp(channel, store), PAGE_ALERT);
    expect(res.status).toBe(200);
    expect(await res.json()).toEqual({ ok: true, outcome: 'posted' });
    expect(channel.calls).toEqual([
      {
        kind: 'post',
        body: {
          content: `🚨 **PAGE** · **macro-db-prod CPU high** ${HERE_TAG}\n🔴 critical\nCPU at 92%.\n[Acknowledge](https://oncall.macro-internal.com/alerts/127)`,
          mentions: [{ entity_type: 'group', entity_id: 'here' }],
        },
      },
    ]);
    expect(await store.get(127)).toEqual({
      messageId: 'message-1',
      post: PAGE_POST,
    });
  });

  test('repeated alert replies in its thread', async () => {
    const channel = fakeChannel();
    const store = createMemoryAlertStore();
    await store.put(127, { messageId: 'message-9', post: PAGE_POST });
    const res = await postWebhook(makeApp(channel, store), PAGE_ALERT);
    expect(await res.json()).toEqual({
      ok: true,
      outcome: 'still_open_replied',
    });
    expect(channel.calls).toEqual([
      {
        kind: 'reply',
        messageId: 'message-9',
        body: {
          content: `⏰ Still open · [Acknowledge](https://oncall.macro-internal.com/alerts/127) ${HERE_TAG}`,
          mentions: [{ entity_type: 'group', entity_id: 'here' }],
        },
      },
    ]);
  });

  test('acknowledgement replies and reacts', async () => {
    const channel = fakeChannel();
    const store = createMemoryAlertStore();
    await store.put(127, { messageId: 'message-9', post: PAGE_POST });
    const res = await postWebhook(
      makeApp(channel, store),
      statusFor(127, 'Acknowledged by Sam')
    );
    expect(await res.json()).toEqual({ ok: true, outcome: 'status_replied' });
    expect(channel.calls).toEqual([
      {
        kind: 'reply',
        messageId: 'message-9',
        body: { content: '👀 Acknowledged by Sam', mentions: [] },
      },
      { kind: 'react', messageId: 'message-9', emoji: '👀' },
    ]);
  });

  test('close replies, reacts, and marks the post resolved', async () => {
    const channel = fakeChannel();
    const store = createMemoryAlertStore();
    await store.put(127, { messageId: 'message-9', post: PAGE_POST });
    const res = await postWebhook(
      makeApp(channel, store),
      statusFor(127, 'Closed by Datadog')
    );
    expect(await res.json()).toEqual({ ok: true, outcome: 'status_replied' });
    expect(channel.calls).toEqual([
      {
        kind: 'reply',
        messageId: 'message-9',
        body: { content: '✅ Closed by Datadog', mentions: [] },
      },
      { kind: 'react', messageId: 'message-9', emoji: '✅' },
      {
        kind: 'edit',
        messageId: 'message-9',
        body: {
          content:
            '✅ Resolved · 🚨 **PAGE** · **macro-db-prod CPU high**\n🔴 critical\nCPU at 92%.\n[Acknowledge](https://oncall.macro-internal.com/alerts/127)',
          mentions: [],
        },
      },
    ]);
  });

  test('close of an alert never posted is dropped', async () => {
    const channel = fakeChannel();
    const res = await postWebhook(
      makeApp(channel, createMemoryAlertStore()),
      statusFor(48, 'Closed by Datadog')
    );
    expect(await res.json()).toEqual({
      ok: true,
      outcome: 'unmatched_close_ignored',
    });
    expect(channel.calls).toEqual([]);
  });

  test('other status change for an unknown alert is posted top-level', async () => {
    const channel = fakeChannel();
    const res = await postWebhook(
      makeApp(channel, createMemoryAlertStore()),
      statusFor(48, 'Acknowledged by Sam')
    );
    expect(await res.json()).toEqual({ ok: true, outcome: 'status_posted' });
    expect(channel.calls).toEqual([
      {
        kind: 'post',
        body: {
          content:
            'Acknowledged by Sam · macro-db-prod CPU high · [Open](https://oncall.macro-internal.com/alerts/48)',
          mentions: [],
        },
      },
    ]);
  });

  test('a Notify bundle posts the service summary, and later bundles edit it', async () => {
    const channel = fakeChannel();
    let now = new Date('2026-12-04T05:25:00Z');
    const app = makeApp(
      channel,
      createMemoryAlertStore(),
      NO_GOALERT,
      () => now
    );

    const first = await postWebhook(app, {
      AppName: 'GoAlert',
      Type: 'AlertBundle',
      ServiceID: 'b4b2c1a6-0000-4000-8000-000000000002',
      ServiceName: 'Notify',
      Count: 46,
      GoAlertURL: 'https://oncall.macro-internal.com/services/notify/alerts',
    });
    now = new Date('2026-12-04T07:45:00Z');
    const second = await postWebhook(app, {
      AppName: 'GoAlert',
      Type: 'AlertBundle',
      ServiceID: 'b4b2c1a6-0000-4000-8000-000000000002',
      ServiceName: 'Notify',
      Count: 75,
      GoAlertURL: 'https://oncall.macro-internal.com/services/notify/alerts',
    });

    expect(await first.json()).toEqual({ ok: true, outcome: 'summary_posted' });
    expect(await second.json()).toEqual({
      ok: true,
      outcome: 'summary_edited',
    });
    expect(channel.calls).toEqual([
      {
        kind: 'post',
        body: {
          content:
            '🔔 · **46 unacknowledged alerts on Notify** · as of 05:25 UTC · [Open](https://oncall.macro-internal.com/services/notify/alerts)',
          mentions: [],
        },
      },
      {
        kind: 'edit',
        messageId: 'message-1',
        body: {
          content:
            '🔔 · **75 unacknowledged alerts on Notify** · as of 07:45 UTC · [Open](https://oncall.macro-internal.com/services/notify/alerts)',
          mentions: [],
        },
      },
    ]);
  });

  test('Notify bundles arriving together post one summary', async () => {
    const channel = fakeChannel();
    const app = makeApp(channel, createMemoryAlertStore());
    const bundle = (Count: number) => ({
      AppName: 'GoAlert',
      Type: 'AlertBundle',
      ServiceID: 'b4b2c1a6-0000-4000-8000-000000000002',
      ServiceName: 'Notify',
      Count,
      GoAlertURL: 'https://oncall.macro-internal.com/services/notify/alerts',
    });

    const responses = await Promise.all([
      postWebhook(app, bundle(93)),
      postWebhook(app, bundle(108)),
    ]);

    expect(await Promise.all(responses.map((res) => res.json()))).toEqual([
      { ok: true, outcome: 'summary_posted' },
      { ok: true, outcome: 'summary_edited' },
    ]);
    expect(channel.calls.map((call) => call.kind)).toEqual(['post', 'edit']);
  });

  test('a Notify summary that can no longer be edited is posted anew', async () => {
    const channel = fakeChannel();
    const app = makeApp(channel, createMemoryAlertStore());
    const bundle = {
      AppName: 'GoAlert',
      Type: 'AlertBundle',
      ServiceID: 'b4b2c1a6-0000-4000-8000-000000000002',
      ServiceName: 'Notify',
      Count: 28,
      GoAlertURL: 'https://oncall.macro-internal.com/services/notify/alerts',
    };

    await postWebhook(app, bundle);
    channel.edit = async () => {
      throw new Error('message deleted');
    };
    const res = await postWebhook(app, bundle);
    const third = await postWebhook(app, bundle);

    expect(await res.json()).toEqual({ ok: true, outcome: 'summary_posted' });
    expect(await third.json()).toEqual({ ok: true, outcome: 'summary_posted' });
    expect(channel.calls.map((call) => call.kind)).toEqual([
      'post',
      'post',
      'post',
    ]);
  });

  test('Notify bundles without a ServiceID keep their services apart', async () => {
    const channel = fakeChannel();
    const app = makeApp(channel, createMemoryAlertStore());

    const first = await postWebhook(app, {
      AppName: 'GoAlert',
      Type: 'AlertBundle',
      ServiceName: 'Notify',
      Count: 3,
      GoAlertURL: 'https://oncall.macro-internal.com/services/notify/alerts',
    });
    const second = await postWebhook(app, {
      AppName: 'GoAlert',
      Type: 'AlertBundle',
      ServiceName: 'Shadow Notify',
      Count: 4,
      GoAlertURL: 'https://oncall.macro-internal.com/services/shadow/alerts',
    });

    expect(await first.json()).toEqual({ ok: true, outcome: 'summary_posted' });
    expect(await second.json()).toEqual({
      ok: true,
      outcome: 'summary_posted',
    });
    expect(channel.calls.map((call) => call.kind)).toEqual(['post', 'post']);
  });

  test('a Notify summary older than a day is posted anew', async () => {
    const channel = fakeChannel();
    let now = new Date('2026-12-03T11:00:00Z');
    const app = makeApp(
      channel,
      createMemoryAlertStore(),
      NO_GOALERT,
      () => now
    );
    const bundle = {
      AppName: 'GoAlert',
      Type: 'AlertBundle',
      ServiceID: 'b4b2c1a6-0000-4000-8000-000000000002',
      ServiceName: 'Notify',
      Count: 28,
      GoAlertURL: 'https://oncall.macro-internal.com/services/notify/alerts',
    };

    await postWebhook(app, bundle);
    now = new Date('2026-12-04T11:00:00Z');
    const res = await postWebhook(app, bundle);

    expect(await res.json()).toEqual({ ok: true, outcome: 'summary_posted' });
    expect(channel.calls.map((call) => call.kind)).toEqual(['post', 'post']);
  });

  test('a page bundle pages, then lists its alerts in the thread', async () => {
    const channel = fakeChannel();
    const lookedUp: string[] = [];
    const goalert: GoAlertApi = {
      unacknowledgedAlerts: async (serviceId) => {
        lookedUp.push(serviceId);
        return {
          alerts: [
            {
              alertId: 2210,
              summary: 'Replica lag high',
              url: 'https://oncall.macro-internal.com/alerts/2210',
            },
            {
              alertId: 2207,
              summary:
                '[P1] [Triggered on {host:macro-db-prod.abc.us-east-1.rds.amazonaws.com}] [PROD] CPU high',
              url: 'https://oncall.macro-internal.com/alerts/2207',
            },
          ],
          more: true,
        };
      },
    };
    const app = makeApp(channel, createMemoryAlertStore(), goalert);

    const res = await postWebhook(app, {
      AppName: 'GoAlert',
      Type: 'AlertBundle',
      ServiceID: 'b4b2c1a6-0000-4000-8000-000000000001',
      ServiceName: 'Grafana critical',
      Count: 6,
      GoAlertURL:
        'https://oncall.macro-internal.com/services/grafana-critical/alerts',
    });
    await Promise.all(deferred.splice(0));

    expect(await res.json()).toEqual({
      ok: true,
      outcome: 'page_bundle_posted',
    });
    expect(lookedUp).toEqual(['b4b2c1a6-0000-4000-8000-000000000001']);
    expect(channel.calls).toEqual([
      {
        kind: 'post',
        body: {
          content: `🚨 **PAGE** · **6 unacknowledged alerts on Grafana critical** · [Acknowledge](https://oncall.macro-internal.com/services/grafana-critical/alerts) ${HERE_TAG}`,
          mentions: [{ entity_type: 'group', entity_id: 'here' }],
        },
      },
      {
        kind: 'reply',
        messageId: 'message-1',
        body: {
          content: [
            'Unacknowledged as of 11:42 UTC:',
            '- Replica lag high · [#2210](https://oncall.macro-internal.com/alerts/2210)',
            '- CPU high — macro-db-prod · [#2207](https://oncall.macro-internal.com/alerts/2207)',
            'More on [the service](https://oncall.macro-internal.com/services/grafana-critical/alerts)',
          ].join('\n'),
          mentions: [],
        },
      },
    ]);
  });

  test('a page bundle still pages when its alerts cannot be listed', async () => {
    const channel = fakeChannel();
    const app = makeApp(channel, createMemoryAlertStore(), {
      unacknowledgedAlerts: async () => {
        throw new Error('GoAlert GraphQL answered HTTP 502');
      },
    });

    const res = await postWebhook(app, {
      AppName: 'GoAlert',
      Type: 'AlertBundle',
      ServiceID: 'b4b2c1a6-0000-4000-8000-000000000001',
      ServiceName: 'Grafana critical',
      Count: 6,
      GoAlertURL:
        'https://oncall.macro-internal.com/services/grafana-critical/alerts',
    });
    await Promise.all(deferred.splice(0));

    expect(res.status).toBe(200);
    expect(channel.calls.map((call) => call.kind)).toEqual(['post']);
  });

  test('a failed channel call returns 502', async () => {
    const channel = fakeChannel();
    channel.post = async () => {
      throw new Error('channel unavailable');
    };
    const store = createMemoryAlertStore();
    const res = await postWebhook(makeApp(channel, store), PAGE_ALERT);
    expect(res.status).toBe(502);
    expect(await store.get(127)).toBeUndefined();
  });
});
