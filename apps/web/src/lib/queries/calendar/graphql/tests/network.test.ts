import { thrownResultErrorHasCode } from '@core/util/result';
import { CombinedError } from '@urql/core';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { make } from 'wonka';
import { fetchCached, fetchUncached } from '../network';

const query = vi.fn();
const networkQuery = vi.fn();
const metadata = vi.fn();

vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: () => ({ query }),
  getGraphqlSoupNetworkClient: () => ({ query: networkQuery }),
}));

vi.mock('@graphql-cache/exchange/normalized-cache-exchange', () => ({
  HYDRATE_ONLY_CONTEXT_KEY: 'hydrateOnly',
  normalizedCacheResultMetadata: () => metadata(),
}));

const respond = (result: object) =>
  query.mockReturnValue({ toPromise: () => Promise.resolve(result) });

describe('fetchCached', () => {
  beforeEach(() => {
    query.mockReset();
    metadata.mockReset();
    respond({ data: { ok: true } });
  });

  it('resolves once a foreground write is acknowledged', async () => {
    metadata.mockReturnValue({
      source: 'live-network',
      persistence: Promise.resolve('7'),
    });
    await expect(fetchCached({} as never, {})).resolves.toEqual({ ok: true });
  });

  it('resolves a hydration that reports its revision', async () => {
    metadata.mockReturnValue({ source: 'live-network', revision: '7' });
    await expect(
      fetchCached({} as never, {}, { hydrateOnly: true })
    ).resolves.toEqual({ ok: true });
    expect(query.mock.calls[0]?.[2]).toMatchObject({ hydrateOnly: true });
  });

  it('rejects when the write fails', async () => {
    metadata.mockReturnValue({
      source: 'live-network',
      persistence: Promise.resolve(undefined),
    });
    await expect(fetchCached({} as never, {})).rejects.toThrow(
      'could not be cached'
    );
  });

  it('rejects a response the cache never saw', async () => {
    metadata.mockReturnValue(undefined);
    await expect(fetchCached({} as never, {})).rejects.toThrow(
      'could not be cached'
    );
  });

  it('rejects network errors before reading cache metadata', async () => {
    const error = new Error('offline');
    respond({ error });
    await expect(fetchCached({} as never, {})).rejects.toBe(error);
    expect(metadata).not.toHaveBeenCalled();
  });

  it('ends the request once aborted when asked to, so nothing is written', async () => {
    let ended = false;
    query.mockReturnValue(
      make(() => () => {
        ended = true;
      })
    );
    const controller = new AbortController();
    const reason = new Error('server answered');
    const reading = fetchCached(
      {} as never,
      {},
      { signal: controller.signal, endOnAbort: true }
    );
    controller.abort(reason);
    await expect(reading).rejects.toBe(reason);
    expect(ended).toBe(true);
    expect(metadata).not.toHaveBeenCalled();
  });
});

describe('fetchUncached', () => {
  let answer: (result: object) => void;
  let endings: number;

  beforeEach(() => {
    networkQuery.mockReset();
    answer = () => {};
    endings = 0;
    networkQuery.mockImplementation(() =>
      make((observer) => {
        answer = (result) => observer.next(result);
        return () => {
          endings += 1;
        };
      })
    );
  });

  it('resolves the first settled answer and ends the request', async () => {
    const reading = fetchUncached({} as never, {});
    answer({ data: { stale: true }, stale: true });
    answer({ data: { partial: true }, hasNext: true });
    answer({ data: { ok: true } });
    await expect(reading).resolves.toEqual({ ok: true });
    expect(networkQuery.mock.calls[0]?.[2]).toEqual({
      requestPolicy: 'network-only',
    });
    expect(endings).toBe(1);
  });

  it('rejects the error the server answered', async () => {
    const error = new Error('offline');
    const reading = fetchUncached({} as never, {});
    answer({ error });
    await expect(reading).rejects.toBe(error);
  });

  it('ends the request and rejects with the reason once aborted', async () => {
    const controller = new AbortController();
    const reading = fetchUncached({} as never, {}, controller.signal);
    const reason = new Error('closed');
    controller.abort(reason);
    await expect(reading).rejects.toBe(reason);
    expect(endings).toBe(1);
  });

  it('sends nothing when the signal is already aborted', async () => {
    const controller = new AbortController();
    const reason = new Error('closed');
    controller.abort(reason);
    await expect(
      fetchUncached({} as never, {}, controller.signal)
    ).rejects.toBe(reason);
    expect(networkQuery).not.toHaveBeenCalled();
  });

  it.each([
    [401, 'UNAUTHORIZED'],
    [403, 'FORBIDDEN'],
  ])(
    'rejects an HTTP %i with the access code the query client does not retry',
    async (status, code) => {
      const refused = new CombinedError({
        response: new Response(null, { status }),
        networkError: new Error('refused'),
      });
      const reading = fetchUncached({} as never, {});
      answer({ error: refused });
      await expect(reading).rejects.toSatisfy((error: unknown) =>
        thrownResultErrorHasCode(error, code)
      );
    }
  );

  it.each(['UNAUTHORIZED', 'FORBIDDEN'])(
    'rejects a GraphQL error coded %s on HTTP 200 with that access code',
    async (code) => {
      const refused = new CombinedError({
        response: new Response(null, { status: 200 }),
        graphQLErrors: [{ message: 'Access denied', extensions: { code } }],
      });
      const reading = fetchUncached({} as never, {});
      answer({ error: refused });
      await expect(reading).rejects.toSatisfy((error: unknown) =>
        thrownResultErrorHasCode(error, code)
      );
    }
  );

  it('rejects an uncoded GraphQL error as it came', async () => {
    const failed = new CombinedError({
      response: new Response(null, { status: 200 }),
      graphQLErrors: ['calendar unavailable'],
    });
    const reading = fetchUncached({} as never, {});
    answer({ error: failed });
    await expect(reading).rejects.toBe(failed);
  });

  it.each([
    { name: 'a list holding a refusal code', code: ['FORBIDDEN'] },
    { name: 'an object with no text', code: { toString: null } },
  ])(
    'rejects a GraphQL error whose code is $name as it came',
    async ({ code }) => {
      const failed = new CombinedError({
        response: new Response(null, { status: 200 }),
        graphQLErrors: [{ message: 'Access denied', extensions: { code } }],
      });
      const reading = fetchUncached({} as never, {});
      answer({ error: failed });
      await expect(reading).rejects.toBe(failed);
    }
  );

  it('rejects with the reason when cancelled after the answer, before it is read', async () => {
    const controller = new AbortController();
    const reading = fetchUncached({} as never, {}, controller.signal);
    answer({ data: { ok: true } });
    const reason = new Error('closed');
    controller.abort(reason);
    await expect(reading).rejects.toBe(reason);
  });
});
