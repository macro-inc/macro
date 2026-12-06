import { afterEach, describe, expect, test } from 'bun:test';
import { createGoAlertApi } from '../src/goalert-api';

const realFetch = globalThis.fetch;

afterEach(() => {
  globalThis.fetch = realFetch;
});

describe('GoAlert API', () => {
  test('sends only variables with the key, and reads the alerts', async () => {
    const requests: { url: string; init: RequestInit }[] = [];
    globalThis.fetch = (async (url: string, init: RequestInit) => {
      requests.push({ url, init });
      return Response.json({
        data: {
          alerts: {
            nodes: [{ alertID: 2210, summary: 'Replica lag high' }],
            pageInfo: { hasNextPage: false },
          },
        },
      });
    }) as unknown as typeof fetch;

    const found = await createGoAlertApi({
      baseUrl: 'https://oncall.macro-internal.com',
      apiKey: 'gql-key',
    }).unacknowledgedAlerts('b4b2c1a6-0000-4000-8000-000000000001');

    expect(found).toEqual({
      alerts: [
        {
          alertId: 2210,
          summary: 'Replica lag high',
          url: 'https://oncall.macro-internal.com/alerts/2210',
        },
      ],
      more: false,
    });
    expect(
      requests.map(({ url, init }) => [url, init.headers, init.body])
    ).toEqual([
      [
        'https://oncall.macro-internal.com/api/graphql',
        {
          authorization: 'Bearer gql-key',
          'content-type': 'application/json',
        },
        '{"variables":{"serviceID":"b4b2c1a6-0000-4000-8000-000000000001"}}',
      ],
    ]);
  });

  test('a GraphQL error throws with its message', async () => {
    globalThis.fetch = (async () =>
      Response.json({
        errors: [{ message: 'wrong query for API key' }],
        data: null,
      })) as unknown as typeof fetch;

    await expect(
      createGoAlertApi({
        baseUrl: 'https://oncall.macro-internal.com',
        apiKey: 'gql-key',
      }).unacknowledgedAlerts('b4b2c1a6-0000-4000-8000-000000000001')
    ).rejects.toThrow('GoAlert GraphQL: wrong query for API key');
  });
});
