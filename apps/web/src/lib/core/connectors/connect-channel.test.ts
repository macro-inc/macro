import { afterEach, describe, expect, it, vi } from 'vitest';
import {
  announceConnectResult,
  type ConnectResult,
  listenForConnectResult,
} from './connect-channel';
import { fakeConnectChannelHub } from './fake-connect-channel';

const LINEAR = { key: 'app/linear', outcome: 'connected' as const };

afterEach(() => {
  vi.useRealTimers();
});

describe('handing a callback result back to the tab that began the connect', () => {
  it('reaches the waiting tab, which acknowledges it with its trace', async () => {
    const hub = fakeConnectChannelHub();
    const results: ConnectResult[] = [];
    listenForConnectResult(
      { key: 'app/linear', traceparent: '00-connect' },
      (result) => results.push(result),
      hub.open()
    );
    const ack = await announceConnectResult(
      { ...LINEAR, traceparent: '00-callback' },
      { ackWithinMs: 1000, channel: hub.open() }
    );
    expect(ack).toMatchObject({ type: 'ack', traceparent: '00-connect' });
    expect(results).toEqual([
      expect.objectContaining({
        key: 'app/linear',
        outcome: 'connected',
        traceparent: '00-callback',
      }),
    ]);
  });

  it('answers nobody when no tab waits for that connector', async () => {
    vi.useFakeTimers();
    const hub = fakeConnectChannelHub();
    const onResult = vi.fn();
    // Another connector, and the same app for a managed account.
    listenForConnectResult({ key: 'app/notion' }, onResult, hub.open());
    listenForConnectResult(
      { key: 'app/linear', account: 'macro|agent@example.com' },
      onResult,
      hub.open()
    );
    const ack = announceConnectResult(LINEAR, {
      ackWithinMs: 1000,
      channel: hub.open(),
    });
    await vi.advanceTimersByTimeAsync(1000);
    expect(await ack).toBeUndefined();
    expect(onResult).not.toHaveBeenCalled();
  });

  it('takes one result and stops listening', async () => {
    const hub = fakeConnectChannelHub();
    const onResult = vi.fn();
    listenForConnectResult({ key: 'app/linear' }, onResult, hub.open());
    const sender = hub.open();
    await announceConnectResult(LINEAR, { ackWithinMs: 10, channel: sender });
    vi.useFakeTimers();
    const second = announceConnectResult(LINEAR, {
      ackWithinMs: 10,
      channel: sender,
    });
    await vi.advanceTimersByTimeAsync(10);
    expect(await second).toBeUndefined();
    expect(onResult).toHaveBeenCalledOnce();
    expect(hub.listening()).toBe(1);
  });

  it('ignores messages that are not results', () => {
    const hub = fakeConnectChannelHub();
    const onResult = vi.fn();
    listenForConnectResult({ key: 'app/linear' }, onResult, hub.open());
    const other = hub.open();
    other.postMessage({ type: 'result', key: 'app/linear' });
    other.postMessage('connected');
    expect(onResult).not.toHaveBeenCalled();
    expect(hub.posted).toHaveLength(2);
  });
});
