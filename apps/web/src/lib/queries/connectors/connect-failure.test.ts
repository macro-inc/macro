import { ThrownResultError } from '@core/util/result';
import {
  CONNECTOR_UPSTREAM_UNAVAILABLE,
  connectorErrorResponse,
} from '@service-cognition/connector-errors';
import { describe, expect, it } from 'vitest';
import { connectFailureMessage } from './connect-failure';

const OUTAGE_BODY = {
  message:
    'The app connection service is temporarily unavailable. Try again in a few minutes.',
  code: 'upstream_unavailable',
};

/** The error `connectConnector` rejects with when the server answers `response`. */
async function rejectionFor(response: Response) {
  return new ThrownResultError([await connectorErrorResponse(response)]);
}

const json = (status: number, body: unknown) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });

describe('connectFailureMessage', () => {
  it("says a provider's outage is temporary", async () => {
    const error = await rejectionFor(json(503, OUTAGE_BODY));

    expect(connectFailureMessage(error, 'Linear')).toBe(
      'Linear can’t be connected right now. Try again in a few minutes.'
    );
  });

  it('says the same when the provider throttles us', async () => {
    const error = await rejectionFor(
      json(503, { ...OUTAGE_BODY, code: 'upstream_rate_limited' })
    );

    expect(error.errors[0]?.code).toBe(CONNECTOR_UPSTREAM_UNAVAILABLE);
    expect(connectFailureMessage(error, 'Linear')).toBe(
      'Linear can’t be connected right now. Try again in a few minutes.'
    );
  });

  it('keeps the plain failure for our own errors and a bare gateway 503', async () => {
    const failures = [
      await rejectionFor(
        json(500, { message: 'the connectors service failed' })
      ),
      await rejectionFor(
        new Response('<html>Service Unavailable</html>', { status: 503 })
      ),
      await rejectionFor(
        json(404, { message: 'linear is not in the catalog' })
      ),
      new Error('The connection was recorded but is not usable'),
    ];

    for (const error of failures)
      expect(connectFailureMessage(error, 'Linear')).toBe(
        'Failed to connect Linear'
      );
  });

  it('keeps the codes the connect flow reads', async () => {
    const error = await rejectionFor(json(404, { message: 'not yet' }));

    expect(error.errors[0]?.code).toBe('NOT_FOUND');
  });
});
