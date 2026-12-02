import { fireAndForget } from '@core/util/fireAndForget';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  createRenderSettle,
  RENDER_CAP_MS,
  RENDER_QUIET_MS,
  type RenderOutcome,
} from './create-render-settle';

/** The outcome so far, without waiting for it. */
function track(outcome: Promise<RenderOutcome>) {
  const seen: { value?: RenderOutcome } = {};
  const read = async () => {
    seen.value = await outcome;
  };
  fireAndForget(read(), 'render-settle-test');
  return seen;
}

describe('createRenderSettle', () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
  });

  it('settles once the page is ready and quiet', async () => {
    const settle = createRenderSettle();
    const seen = track(settle.outcome);
    await vi.advanceTimersByTimeAsync(2_000);
    expect(seen.value).toBeUndefined();

    settle.ready();
    await vi.advanceTimersByTimeAsync(RENDER_QUIET_MS - 1);
    expect(seen.value).toBeUndefined();
    await vi.advanceTimersByTimeAsync(1);
    expect(seen.value).toEqual({ ok: true });
  });

  it('waits for requests in flight, and a quiet spell after the last', async () => {
    const settle = createRenderSettle();
    const seen = track(settle.outcome);
    settle.ready();
    settle.requestStarted();
    settle.requestStarted();
    await vi.advanceTimersByTimeAsync(3_000);
    expect(seen.value).toBeUndefined();

    settle.requestEnded();
    await vi.advanceTimersByTimeAsync(3_000);
    expect(seen.value).toBeUndefined();

    settle.requestEnded();
    await vi.advanceTimersByTimeAsync(RENDER_QUIET_MS / 2);
    // A request that starts within the quiet spell restarts it.
    settle.requestStarted();
    settle.requestEnded();
    await vi.advanceTimersByTimeAsync(RENDER_QUIET_MS - 1);
    expect(seen.value).toBeUndefined();
    await vi.advanceTimersByTimeAsync(1);
    expect(seen.value).toEqual({ ok: true });
  });

  it('waits for the fonts', async () => {
    let fontsLoaded = () => {};
    const fontsReady = new Promise<void>((resolve) => {
      fontsLoaded = resolve;
    });
    const settle = createRenderSettle({ fontsReady });
    const seen = track(settle.outcome);
    settle.ready();
    await vi.advanceTimersByTimeAsync(RENDER_QUIET_MS * 2);
    expect(seen.value).toBeUndefined();
    fontsLoaded();
    await vi.advanceTimersByTimeAsync(0);
    expect(seen.value).toEqual({ ok: true });
  });

  it('takes a ready page that keeps asking at the cap', async () => {
    const settle = createRenderSettle();
    const seen = track(settle.outcome);
    settle.ready();
    settle.requestStarted();
    await vi.advanceTimersByTimeAsync(RENDER_CAP_MS - 1);
    expect(seen.value).toBeUndefined();
    await vi.advanceTimersByTimeAsync(1);
    expect(seen.value).toEqual({ ok: true });
  });

  it('gives up on a page that never got ready', async () => {
    const settle = createRenderSettle();
    const seen = track(settle.outcome);
    await vi.advanceTimersByTimeAsync(RENDER_CAP_MS);
    expect(seen.value).toEqual({ ok: false, reason: 'not_ready' });
  });

  it('reports a refused frame, and nothing after the outcome', async () => {
    const settle = createRenderSettle();
    const seen = track(settle.outcome);
    settle.refused();
    await vi.advanceTimersByTimeAsync(0);
    expect(seen.value).toEqual({ ok: false, reason: 'refused' });

    settle.ready();
    await vi.advanceTimersByTimeAsync(RENDER_CAP_MS);
    expect(seen.value).toEqual({ ok: false, reason: 'refused' });
  });
});
