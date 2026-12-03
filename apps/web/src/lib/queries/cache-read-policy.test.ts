import { type Span, Telemetry } from '@macro-inc/observability';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { CACHE_READ_DEADLINE_MS, cacheReadSummary } from './cache-read';
import { createCacheReadPolicy } from './cache-read-policy';

function mountPolicy(scope: () => string) {
  return createRoot((dispose) => ({
    dispose,
    policy: createCacheReadPolicy({
      scope,
      waiting: () => true,
      surface: () => 'soup-by-id',
    }),
  }));
}

describe('a direct read that fails before its status does', () => {
  afterEach(() => {
    vi.restoreAllMocks();
    vi.useRealTimers();
  });

  it('ends its span once when the scope changes in the same turn', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const ends = vi.fn();
    const span = Telemetry.span.bind(Telemetry);
    vi.spyOn(Telemetry, 'span').mockImplementation((name, options) =>
      name === 'cache_read.direct'
        ? ({
            setAttr() {},
            event() {},
            run: <T>(work: () => T) => work(),
            end: ends,
          } as unknown as Span)
        : span(name, options)
    );
    const [scope, setScope] = createSignal('first');
    const read = mountPolicy(scope);
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      const direct = read.policy.direct();
      if (!direct) throw new Error('no direct read started');
      read.policy.directFailed(direct);
      setScope('second');
      await vi.advanceTimersByTimeAsync(0);
      expect(ends).toHaveBeenCalledTimes(1);
    } finally {
      read.dispose();
    }
  });

  it('counts only its failure when a cache answer follows in the same turn', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const recorded = vi.spyOn(cacheReadSummary, 'record');
    const read = mountPolicy(() => 'scope');
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      const direct = read.policy.direct();
      if (!direct) throw new Error('no direct read started');
      read.policy.directFailed(direct);
      expect(read.policy.cacheAnswered('scope', 'cache')).toBe(true);
      await vi.advanceTimersByTimeAsync(0);
      expect(recorded).toHaveBeenCalledWith('soup-by-id', {
        kind: 'direct',
        event: 'failed',
      });
      expect(recorded).not.toHaveBeenCalledWith('soup-by-id', {
        kind: 'direct',
        event: 'cache-won',
      });
      expect(read.policy.direct()?.status).toBe('failed');
    } finally {
      read.dispose();
    }
  });
});

describe('a direct read that landed', () => {
  afterEach(() => {
    vi.restoreAllMocks();
    vi.useRealTimers();
  });

  it('gives way to the cache’s own answer, counted once as replaced', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const recorded = vi.spyOn(cacheReadSummary, 'record');
    const read = mountPolicy(() => 'scope');
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      const direct = read.policy.direct();
      if (!direct) throw new Error('no direct read started');
      read.policy.directLanded(direct);
      await vi.advanceTimersByTimeAsync(0);
      recorded.mockClear();
      expect(read.policy.cacheAnswered('scope', 'cache')).toBe(true);
      expect(read.policy.direct()).toBeUndefined();
      expect(recorded.mock.calls).toEqual([
        ['soup-by-id', { kind: 'direct', event: 'replaced' }],
      ]);
    } finally {
      read.dispose();
    }
  });

  it('keeps showing when the cache fails or cannot be read', async () => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'performance'] });
    const recorded = vi.spyOn(cacheReadSummary, 'record');
    const read = mountPolicy(() => 'scope');
    try {
      await vi.advanceTimersByTimeAsync(CACHE_READ_DEADLINE_MS);
      const direct = read.policy.direct();
      if (!direct) throw new Error('no direct read started');
      read.policy.directLanded(direct);
      await vi.advanceTimersByTimeAsync(0);
      recorded.mockClear();
      expect(read.policy.cacheAnswered('scope', 'cache-error')).toBe(false);
      expect(read.policy.cacheAnswered('scope', 'no-cache')).toBe(false);
      expect(read.policy.direct()?.status).toBe('landed');
      expect(recorded).not.toHaveBeenCalled();
    } finally {
      read.dispose();
    }
  });
});
