import { fetchWithToken } from '@core/util/fetchWithToken';
import { ok } from 'neverthrow';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { cognitionApiServiceClient } from './client';
import {
  connectorBadRequestFilter,
  connectorErrorResponse,
} from './connector-errors';

vi.mock('@core/util/fetchWithToken', () => ({
  fetchWithToken: vi.fn(async () => ok({})),
}));
vi.mock(import('@core/constant/servers'), async (importOriginal) => {
  const actual = await importOriginal();
  return {
    ...actual,
    SERVER_HOSTS: {
      ...actual.SERVER_HOSTS,
      'cognition-service': 'https://cognition.test',
    },
  };
});

const AGENT = 'macro|ada@example.com';
const TEAMMATE_BASE =
  'https://cognition.test/teammates/macro%7Cada%40example.com/connectors';

beforeEach(() => {
  vi.mocked(fetchWithToken).mockClear();
});

describe('connector routes', () => {
  it("send the viewer's own changes to /connectors", async () => {
    await cognitionApiServiceClient.listConnectors();
    await cognitionApiServiceClient.removeConnector({ key: 'app/linear' });
    expect(vi.mocked(fetchWithToken).mock.calls.map((call) => call[0])).toEqual(
      [
        'https://cognition.test/connectors',
        'https://cognition.test/connectors/app/linear',
      ]
    );
  });

  it("send a teammate's to its own routes, with the same bodies", async () => {
    await cognitionApiServiceClient.listConnectors({ account: AGENT });
    await cognitionApiServiceClient.addConnectorServer({
      account: AGENT,
      name: 'Docs',
      url: 'https://mcp.example.com/mcp',
    });
    await cognitionApiServiceClient.startConnectorConnect({
      account: AGENT,
      key: 'app/linear',
    });
    await cognitionApiServiceClient.completeConnectorConnect({
      account: AGENT,
      key: 'app/linear',
    });
    await cognitionApiServiceClient.updateConnector({
      account: AGENT,
      key: 'server/aHR0cHM6Ly94',
      enabled: false,
    });
    await cognitionApiServiceClient.removeConnector({
      account: AGENT,
      key: 'app/linear',
    });

    expect(vi.mocked(fetchWithToken).mock.calls).toEqual([
      [TEAMMATE_BASE, { method: 'GET' }],
      [
        TEAMMATE_BASE,
        {
          method: 'POST',
          body: JSON.stringify({
            name: 'Docs',
            url: 'https://mcp.example.com/mcp',
          }),
          errorResponseFilter: connectorBadRequestFilter,
        },
      ],
      [
        `${TEAMMATE_BASE}/app/linear/connect`,
        { method: 'POST', errorResponseHandler: connectorErrorResponse },
      ],
      [
        `${TEAMMATE_BASE}/app/linear/complete`,
        { method: 'POST', errorResponseHandler: connectorErrorResponse },
      ],
      [
        `${TEAMMATE_BASE}/server/aHR0cHM6Ly94`,
        {
          method: 'PATCH',
          body: JSON.stringify({ enabled: false }),
          errorResponseFilter: connectorBadRequestFilter,
        },
      ],
      [`${TEAMMATE_BASE}/app/linear`, { method: 'DELETE' }],
    ]);
  });
});
