import type {
  SyncHost,
  SyncRunOutcome,
  SyncStartArgs,
} from '@graphql-cache/sync-protocol';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { runSyncPass } from './run';

const mailProfile = vi.hoisted(() => ({
  read: async () => ({ profile: 'v5' }),
}));
vi.mock('@service-storage/mail-cache-profile', () => ({
  mailCacheProfile: () => mailProfile.read(),
}));
const fetchToken = vi.hoisted(() => vi.fn(async () => ({})));
vi.mock('@core/auth/session-refresh', () => ({ fetchToken }));

const COMPLETE: SyncRunOutcome = {
  ok: true,
  result: { reason: 'complete', durationMs: 1, bytes: 0, lanes: [] },
};

function host() {
  return {
    syncStart: vi.fn(async (_args: SyncStartArgs) => COMPLETE),
    syncStop: vi.fn(async () => {}),
    syncState: vi.fn(async () => []),
  } satisfies SyncHost;
}

afterEach(() => {
  mailProfile.read = async () => ({ profile: 'v5' });
});

describe('runSyncPass', () => {
  it('names the pass and leaves planning the lanes to the server', async () => {
    const cache = host();
    await expect(
      runSyncPass(
        cache,
        'second',
        {
          completedSince: '2026-11-02T00:00:00.000Z',
          skipLanes: new Set(['email-older']),
          maxPages: 20,
        },
        { traceparent: '00-trace-span-01' }
      )
    ).resolves.toEqual(COMPLETE);
    const [args] = cache.syncStart.mock.calls[0] ?? [];
    expect(args).toMatchObject({
      pass: 'second',
      headers: {
        'x-macro-mail-cache-profile': 'v5',
        traceparent: '00-trace-span-01',
      },
      calendar: {
        timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone,
      },
      completedSince: '2026-11-02T00:00:00.000Z',
      skipLanes: ['email-older'],
      maxPages: 20,
    });
    expect(args?.url).toMatch(/\/items\/soup\/graphql\/stream$/);
    expect(cache.syncState).not.toHaveBeenCalled();
  });

  it('asks for no calendar windows while calendars read REST', async () => {
    const cache = host();
    await runSyncPass(cache, 'first', {
      calendar: false,
      skipLanes: new Set(),
    });
    const [args] = cache.syncStart.mock.calls[0] ?? [];
    expect(args).not.toHaveProperty('calendar');
    expect(args).not.toHaveProperty('skipLanes');
    expect(args).not.toHaveProperty('maxPages');
  });

  it('starts no run once aborted, even while it reads the request headers', async () => {
    const cache = host();
    const aborted = new AbortController();
    aborted.abort();
    await expect(
      runSyncPass(cache, 'first', {}, {}, aborted.signal)
    ).resolves.toEqual({ ok: false, failure: { kind: 'aborted' } });

    let answerProfile: (profile: { profile: string }) => void = () => {};
    mailProfile.read = () =>
      new Promise((resolve) => {
        answerProfile = resolve;
      });
    const abortedLater = new AbortController();
    const outcome = runSyncPass(cache, 'first', {}, {}, abortedLater.signal);
    abortedLater.abort();
    answerProfile({ profile: 'v5' });
    await expect(outcome).resolves.toEqual({
      ok: false,
      failure: { kind: 'aborted' },
    });
    expect(cache.syncStart).not.toHaveBeenCalled();
  });

  // Without it every retry of the stream would send the expired cookie again.
  it('refreshes the session after a 401 and before the caller retries', async () => {
    const cache = host();
    const expired: SyncRunOutcome = {
      ok: false,
      failure: { kind: 'http', status: 401 },
    };
    cache.syncStart.mockResolvedValueOnce(expired);
    fetchToken.mockClear();
    await expect(runSyncPass(cache, 'first')).resolves.toEqual(expired);
    expect(fetchToken).toHaveBeenCalledOnce();

    cache.syncStart.mockResolvedValueOnce({
      ok: false,
      failure: { kind: 'http', status: 503 },
    });
    await runSyncPass(cache, 'first');
    expect(fetchToken).toHaveBeenCalledOnce();
  });
});
