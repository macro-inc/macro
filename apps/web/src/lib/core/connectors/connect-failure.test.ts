import { ThrownResultError } from '@core/util/result';
import {
  CONNECTOR_MISCONFIGURED,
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
const UNAVAILABLE =
  'Linear can’t be connected right now. Try again in a few minutes.';
const FALLBACK = 'Failed to connect Linear';

/** The error `connectConnector` rejects with when the server answers `response`. */
async function rejectionFor(response: Response) {
  return new ThrownResultError([await connectorErrorResponse(response)]);
}

const json = (status: number, body: unknown) =>
  new Response(JSON.stringify(body), {
    status,
    headers: { 'Content-Type': 'application/json' },
  });

const linear = (error: unknown) =>
  connectFailureMessage({ error, key: 'app/linear', name: 'Linear' }, FALLBACK);

describe('connectFailureMessage', () => {
  it("says a provider's outage is temporary, naming the app", async () => {
    const error = await rejectionFor(json(503, OUTAGE_BODY));

    expect(linear(error)).toBe(UNAVAILABLE);
  });

  it('says the same when the provider throttles us', async () => {
    const error = await rejectionFor(
      json(503, { ...OUTAGE_BODY, code: 'upstream_rate_limited' })
    );

    expect(error.errors[0]?.code).toBe(CONNECTOR_UPSTREAM_UNAVAILABLE);
    expect(linear(error)).toBe(UNAVAILABLE);
  });

  it('keeps the fallback for our own errors and a bare gateway 503', async () => {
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

    for (const error of failures) expect(linear(error)).toBe(FALLBACK);
  });

  it("says an app can't be connected only when the server reports an outage", async () => {
    expect(linear(await rejectionFor(json(503, OUTAGE_BODY)))).toBe(
      UNAVAILABLE
    );
    expect(linear(new Error('failed'))).toBe(FALLBACK);
  });

  it("says a connect the connection service refused is Macro's to fix", async () => {
    const error = await rejectionFor(
      json(502, {
        code: 'connect_misconfigured',
        message: "the app can't be connected right now",
      })
    );

    expect(error.errors[0]?.code).toBe(CONNECTOR_MISCONFIGURED);
    expect(linear(error)).toBe(
      'Linear can’t be connected right now; we’re looking into it.'
    );
  });

  it('asks to connect again when the consent was declined or went stale', async () => {
    for (const status of [400, 409]) {
      const error = await rejectionFor(
        json(status, {
          code: 'reconnect_required',
          message: 'the app must be connected again',
        })
      );

      expect(linear(error)).toBe(
        'Linear wasn’t connected. Try connecting it again.'
      );
    }
  });

  it('keeps the fallback for a code it does not know', async () => {
    const error = await rejectionFor(
      json(502, { code: 'something_new', message: 'x' })
    );

    expect(error.errors[0]?.code).toBe('HTTP_ERROR');
    expect(linear(error)).toBe(FALLBACK);
  });

  it('keeps the codes the connect flow reads', async () => {
    const error = await rejectionFor(json(404, { message: 'not yet' }));

    expect(error.errors[0]?.code).toBe('NOT_FOUND');
  });
});
