import { QueryObserver } from '@tanstack/query-core';
import { QueryClient } from '@tanstack/solid-query';
import { err, ok } from 'neverthrow';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { agentSessionKeys } from './keys';
import { agentSessionQueryOptions, readAgentSessionAgain } from './session';

const getSession = vi.hoisted(() => vi.fn());

vi.mock('@service-agent-harness/client', () => ({
  agentHarnessServiceClient: { get: getSession },
}));

const STARTING = ok({ status: { kind: 'no_messages' } });
const READY = ok({ status: { kind: 'event', event: 'acp_ready' } });
const refusal = (code: string) => err([{ code, message: code }]);

let queryClient: QueryClient;
let unsubscribe: (() => void) | undefined;

function watchSession(id: string) {
  const observer = new QueryObserver(queryClient, agentSessionQueryOptions(id));
  unsubscribe = observer.subscribe(() => {});
}

beforeEach(() => {
  vi.useFakeTimers();
  queryClient = new QueryClient();
  getSession.mockReset();
});

afterEach(() => {
  unsubscribe?.();
  unsubscribe = undefined;
  queryClient.clear();
  vi.useRealTimers();
});

it.each(['UNAUTHORIZED', 'FORBIDDEN'])(
  'reads a session refused with %s once, and again after a grant',
  async (code) => {
    getSession.mockResolvedValue(refusal(code));
    watchSession('s1');
    await vi.advanceTimersByTimeAsync(0);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(getSession).toHaveBeenCalledOnce();

    getSession.mockResolvedValue(STARTING);
    await readAgentSessionAgain(queryClient, 's1');
    expect(getSession).toHaveBeenCalledTimes(2);
    await vi.advanceTimersByTimeAsync(5_000);
    expect(getSession).toHaveBeenCalledTimes(3);
  }
);

it('polls a session read before its create lands until it is ready', async () => {
  getSession
    .mockResolvedValueOnce(refusal('NOT_FOUND'))
    .mockResolvedValueOnce(STARTING)
    .mockResolvedValue(READY);
  watchSession('s1');
  await vi.advanceTimersByTimeAsync(0);
  await vi.advanceTimersByTimeAsync(10_000);
  expect(getSession).toHaveBeenCalledTimes(3);
  await vi.advanceTimersByTimeAsync(60_000);
  expect(getSession).toHaveBeenCalledTimes(3);
});

it('keeps polling a starting session through a failed fetch', async () => {
  getSession
    .mockResolvedValueOnce(STARTING)
    .mockResolvedValueOnce(err([{ code: 'NETWORK_ERROR', message: 'offline' }]))
    .mockResolvedValue(READY);
  watchSession('s1');
  await vi.advanceTimersByTimeAsync(0);
  await vi.advanceTimersByTimeAsync(10_000);
  expect(getSession).toHaveBeenCalledTimes(3);
  await vi.advanceTimersByTimeAsync(60_000);
  expect(getSession).toHaveBeenCalledTimes(3);
});

it('keeps polling a session granted while a refused read is in flight', async () => {
  let refuse = () => {};
  getSession
    .mockReturnValueOnce(
      new Promise((resolve) => {
        refuse = () => resolve(refusal('UNAUTHORIZED'));
      })
    )
    .mockResolvedValue(STARTING);
  watchSession('s1');
  await vi.advanceTimersByTimeAsync(0);

  // The grant lands first; the read from before it is refused afterwards.
  const readAgain = readAgentSessionAgain(queryClient, 's1');
  refuse();
  await readAgain;
  await vi.advanceTimersByTimeAsync(0);
  expect(
    queryClient.getQueryData(agentSessionKeys.detail('s1').queryKey)
  ).toEqual({ status: { kind: 'no_messages' } });
  await vi.advanceTimersByTimeAsync(5_000);
  expect(getSession).toHaveBeenCalledTimes(3);
});
