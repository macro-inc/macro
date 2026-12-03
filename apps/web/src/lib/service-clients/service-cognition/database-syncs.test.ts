import { describe, expect, it, vi } from 'vitest';
import { databaseSyncsClient, rateLimit } from './database-syncs';

const sent = vi.hoisted(() => ({
  errorResponseHandler: undefined as
    | ((response: Response) => Promise<unknown>)
    | undefined,
}));

vi.mock('@core/util/fetchWithToken', () => ({
  fetchWithToken: (
    _: string,
    init: { errorResponseHandler: (response: Response) => Promise<unknown> }
  ) => {
    sent.errorResponseHandler = init.errorResponseHandler;
    return Promise.resolve({ isErr: () => false, value: {} });
  },
}));

async function errorFor(response: Response) {
  await databaseSyncsClient.listSources();
  return sent.errorResponseHandler?.(response);
}

describe('database sync errors', () => {
  it('keeps the wait a rate limit asked for', async () => {
    const error = await errorFor(
      new Response(null, { status: 429, headers: { 'Retry-After': '30' } })
    );

    expect(error).toMatchObject({
      code: 'RATE_LIMITED',
      retryAfterSeconds: 30,
    });
    expect(rateLimit([error as never])).toEqual({ retryAfterSeconds: 30 });
  });

  it('reports a rate limit without a usable Retry-After as no known wait', async () => {
    const error = await errorFor(
      new Response(null, { status: 429, headers: { 'Retry-After': 'soon' } })
    );

    expect(rateLimit([error as never])).toEqual({
      retryAfterSeconds: undefined,
    });
  });

  it('classifies other failures by status', async () => {
    expect(await errorFor(new Response(null, { status: 409 }))).toMatchObject({
      code: 'CONFLICT',
    });
    expect(rateLimit([{ code: 'CONFLICT', message: '' } as never])).toBe(
      undefined
    );
  });

  it('tells a taken sync id apart from conflicts a retry may clear', async () => {
    expect(
      await errorFor(
        Response.json({ message: 'the id names another sync' }, { status: 409 })
      )
    ).toMatchObject({ code: 'SYNC_ID_TAKEN' });
    expect(
      await errorFor(
        Response.json({ message: 'connect the source first' }, { status: 409 })
      )
    ).toMatchObject({ code: 'CONFLICT' });
  });
});
