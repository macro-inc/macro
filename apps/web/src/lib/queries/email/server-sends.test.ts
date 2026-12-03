import { Telemetry } from '@macro-inc/observability';
import { readPendingEmailSends } from '@service-storage/email-send';
import type { PendingEmailSendsQuery } from '@service-storage/graphql/generated/graphql';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { readEmailSendIntents, watchEmailSends } from './send-queue';
import {
  loadMoreServerEmailSends,
  refreshServerEmailSends,
  serverEmailSends,
  serverEmailSendsError,
  serverSendAccount,
  setServerSendSession,
} from './server-sends';

const gateway = vi.hoisted(() => ({
  addEventListener: vi.fn(),
  removeEventListener: vi.fn(),
}));

vi.mock('@service-connection/websocket', () => ({ ws: gateway }));

function openGateway() {
  for (const [event, listener] of gateway.addEventListener.mock.calls) {
    if (event === 'open') listener(gateway, new Event('open'));
  }
}

function receiveGatewayFrame(type: string, traceparent?: string) {
  for (const [event, listener] of gateway.addEventListener.mock.calls) {
    if (event === 'message') {
      listener(gateway, { data: { type, data: '{}', trace: { traceparent } } });
    }
  }
}

vi.mock('@service-storage/email-send', () => ({
  readPendingEmailSends: vi.fn(),
}));
vi.mock('./send-queue', () => ({
  readEmailSendIntents: vi.fn(),
  watchEmailSends: vi.fn(),
}));

const pending: PendingEmailSendsQuery['user'] = {
  id: 'owner',
  pendingEmailSends: {
    nextCursor: null,
    attempts: [
      {
        linkId: 'inbox',
        attempt: {
          attemptId: 'other-device-send',
          status: 'ACCEPTED',
          message: null,
          threadId: 'thread',
          sendTime: null,
        },
      },
    ],
  },
};

const nothingPending: PendingEmailSendsQuery['user'] = {
  id: 'owner',
  pendingEmailSends: { nextCursor: null, attempts: [] },
};
const withStatus = (
  status: PendingEmailSendsQuery['user']['pendingEmailSends']['attempts'][number]['attempt']['status'],
  sendTime: string | null = null
): PendingEmailSendsQuery['user'] => ({
  id: 'owner',
  pendingEmailSends: {
    nextCursor: null,
    attempts: [
      {
        linkId: 'inbox',
        attempt: {
          ...pending.pendingEmailSends.attempts[0].attempt,
          status,
          sendTime,
        },
      },
    ],
  },
});

let journalChanged: () => void = () => {};
let visibility: DocumentVisibilityState = 'visible';
const show = (state: DocumentVisibilityState) => {
  visibility = state;
  document.dispatchEvent(new Event('visibilitychange'));
};
const reads = () => vi.mocked(readPendingEmailSends).mock.calls.length;

beforeEach(() => {
  vi.useFakeTimers();
  gateway.addEventListener.mockClear();
  gateway.removeEventListener.mockClear();
  visibility = 'visible';
  vi.spyOn(document, 'visibilityState', 'get').mockImplementation(
    () => visibility
  );
  vi.mocked(readPendingEmailSends).mockReset().mockResolvedValue(pending);
  vi.mocked(readEmailSendIntents).mockReset().mockResolvedValue([]);
  vi.mocked(watchEmailSends)
    .mockReset()
    .mockImplementation((changed) => {
      journalChanged = changed;
      return () => {};
    });
  vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(true);
});
afterEach(() => {
  setServerSendSession(undefined);
  vi.restoreAllMocks();
  vi.useRealTimers();
});

it('loads sends from other devices on sign-in without a local send or rollout flag', async () => {
  setServerSendSession('owner');
  await vi.waitFor(() =>
    expect(serverEmailSends()).toEqual(pending.pendingEmailSends.attempts)
  );
  expect(readPendingEmailSends).toHaveBeenCalledTimes(1);
});

it('waits offline and refreshes server sends on reconnect', async () => {
  vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(false);
  setServerSendSession('owner');
  await refreshServerEmailSends();
  expect(readPendingEmailSends).not.toHaveBeenCalled();
  vi.spyOn(navigator, 'onLine', 'get').mockReturnValue(true);
  openGateway();
  await refreshServerEmailSends();
  expect(serverEmailSends()).toEqual(pending.pendingEmailSends.attempts);
});

it('restores the idle fallback when the browser goes online with the same gateway', async () => {
  const online = vi.spyOn(navigator, 'onLine', 'get');
  vi.mocked(readPendingEmailSends).mockResolvedValue(nothingPending);
  setServerSendSession('owner');
  await vi.advanceTimersByTimeAsync(0);

  window.dispatchEvent(new Event('online'));
  await vi.advanceTimersByTimeAsync(0);
  expect(reads()).toBe(1);

  online.mockReturnValue(false);
  await vi.advanceTimersByTimeAsync(5 * 60_000);
  expect(reads()).toBe(1);

  online.mockReturnValue(true);
  vi.mocked(readPendingEmailSends).mockResolvedValue(pending);
  window.dispatchEvent(new Event('online'));
  await vi.advanceTimersByTimeAsync(0);
  expect(reads()).toBe(2);
  expect(serverEmailSends()).toEqual(pending.pendingEmailSends.attempts);
});

it('answers a refresh made during a read with a read that started after it', async () => {
  const first = Promise.withResolvers<PendingEmailSendsQuery['user']>();
  vi.mocked(readPendingEmailSends)
    .mockImplementationOnce(() => first.promise)
    .mockResolvedValueOnce({
      ...pending,
      pendingEmailSends: { nextCursor: null, attempts: [] },
    });
  setServerSendSession('owner');
  const refresh = refreshServerEmailSends();
  first.resolve(pending);
  await refresh;
  expect(readPendingEmailSends).toHaveBeenCalledTimes(2);
  expect(serverEmailSends()).toEqual([]);
});

it('discards an in-flight status response after sign-out', async () => {
  const response = Promise.withResolvers<PendingEmailSendsQuery['user']>();
  const started = Promise.withResolvers<AbortSignal>();
  vi.mocked(readPendingEmailSends).mockImplementationOnce((_, signal) => {
    started.resolve(signal);
    return response.promise;
  });
  setServerSendSession('owner');
  const refresh = refreshServerEmailSends();
  const signal = await started.promise;
  setServerSendSession(undefined);
  expect(signal.aborted).toBe(true);
  response.resolve(pending);
  await refresh;
  expect(serverSendAccount()).toBeUndefined();
  expect(serverEmailSends()).toEqual([]);
});

it('uses a push before the idle recovery deadline', async () => {
  vi.mocked(readPendingEmailSends).mockResolvedValue(nothingPending);
  setServerSendSession('owner');
  await vi.advanceTimersByTimeAsync(4 * 60_000);
  expect(reads()).toBe(1);

  vi.mocked(readPendingEmailSends).mockResolvedValue(pending);
  const remoteContext = vi.spyOn(Telemetry, 'remoteContext');
  const traceparent = '00-0123456789abcdef0123456789abcdef-0123456789abcdef-01';
  receiveGatewayFrame('pending_email_sends_changed', traceparent);
  await vi.advanceTimersByTimeAsync(1_000);
  expect(remoteContext).toHaveBeenCalledWith(traceparent);
  expect(reads()).toBe(2);
  expect(serverEmailSends()).toEqual(pending.pendingEmailSends.attempts);
});

it('recovers silent relay outages before and after seeing a push', async () => {
  vi.mocked(readPendingEmailSends).mockResolvedValue(nothingPending);
  setServerSendSession('owner');
  await vi.advanceTimersByTimeAsync(5 * 60_000 - 1);
  expect(reads()).toBe(1);

  vi.mocked(readPendingEmailSends).mockResolvedValue(withStatus('FAILED'));
  await vi.advanceTimersByTimeAsync(1);
  expect(serverEmailSends()).toEqual(
    withStatus('FAILED').pendingEmailSends.attempts
  );

  vi.mocked(readPendingEmailSends).mockResolvedValue(nothingPending);
  receiveGatewayFrame('pending_email_sends_changed');
  await vi.advanceTimersByTimeAsync(1_000);
  expect(serverEmailSends()).toEqual([]);

  vi.mocked(readPendingEmailSends).mockResolvedValue(
    withStatus('DELIVERY_UNCONFIRMED')
  );
  await vi.advanceTimersByTimeAsync(5 * 60_000);
  expect(serverEmailSends()).toEqual(
    withStatus('DELIVERY_UNCONFIRMED').pendingEmailSends.attempts
  );
});

it('catches up a missed push on visibility after the recovery deadline', async () => {
  vi.mocked(readPendingEmailSends).mockResolvedValue(nothingPending);
  setServerSendSession('owner');
  await vi.advanceTimersByTimeAsync(60_000);
  show('hidden');

  vi.mocked(readPendingEmailSends).mockResolvedValue(pending);
  await vi.advanceTimersByTimeAsync(5 * 60_000);
  expect(reads()).toBe(1);

  show('visible');
  await vi.advanceTimersByTimeAsync(0);
  expect(reads()).toBe(2);
  expect(serverEmailSends()).toEqual(pending.pendingEmailSends.attempts);
});

it('retries a failed idle baseline without a gateway event', async () => {
  vi.mocked(readPendingEmailSends).mockRejectedValueOnce(
    new Error('failed baseline')
  );
  vi.mocked(readPendingEmailSends).mockResolvedValue(nothingPending);
  setServerSendSession('owner');
  await vi.advanceTimersByTimeAsync(5 * 60_000);
  expect(reads()).toBe(2);
  expect(serverEmailSendsError()).toBeUndefined();
});

it('groups delivery bursts before reading requested pages', async () => {
  vi.mocked(readPendingEmailSends).mockImplementation(async (after) =>
    after
      ? nothingPending
      : {
          ...pending,
          pendingEmailSends: {
            ...pending.pendingEmailSends,
            nextCursor: 'more',
          },
        }
  );
  setServerSendSession('owner');
  await vi.advanceTimersByTimeAsync(0);
  await loadMoreServerEmailSends();
  expect(reads()).toBe(3);

  receiveGatewayFrame('pending_email_sends_changed');
  await vi.advanceTimersByTimeAsync(300);
  receiveGatewayFrame('pending_email_sends_changed');
  await vi.advanceTimersByTimeAsync(300);
  receiveGatewayFrame('pending_email_sends_changed');
  expect(reads()).toBe(3);
  await vi.advanceTimersByTimeAsync(400);
  expect(reads()).toBe(5);
  expect(
    vi
      .mocked(readPendingEmailSends)
      .mock.calls.slice(-2)
      .map(([cursor]) => cursor)
  ).toEqual([undefined, 'more']);
});

it.each([
  ['a failed send', withStatus('FAILED')],
  ['an unconfirmed send', withStatus('DELIVERY_UNCONFIRMED')],
  ['a sent message', withStatus('SENT')],
  [
    'a send scheduled for tomorrow',
    withStatus('ACCEPTED', new Date(Date.now() + 86_400_000).toISOString()),
  ],
])('does not poll for %s', async (_, response) => {
  vi.mocked(readPendingEmailSends).mockResolvedValue(response);
  setServerSendSession('owner');
  await vi.advanceTimersByTimeAsync(10_000);
  const settled = reads();
  await vi.advanceTimersByTimeAsync(60_000);
  expect(reads()).toBe(settled);
});

it.each([
  ['accepted', withStatus('ACCEPTED')],
  ['sending', withStatus('SENDING')],
  [
    'overdue',
    withStatus('ACCEPTED', new Date(Date.now() - 1000).toISOString()),
  ],
])('reads every ten seconds while a send is %s', async (_, response) => {
  vi.mocked(readPendingEmailSends).mockResolvedValue(response);
  setServerSendSession('owner');
  await vi.advanceTimersByTimeAsync(10_000);
  const started = reads();
  await vi.advanceTimersByTimeAsync(60_000);
  expect(reads()).toBe(started + 6);
});

it('stops polling once the send is gone', async () => {
  vi.mocked(readPendingEmailSends).mockResolvedValue(withStatus('SENDING'));
  setServerSendSession('owner');
  await vi.advanceTimersByTimeAsync(30_000);
  vi.mocked(readPendingEmailSends).mockResolvedValue(nothingPending);
  await vi.advanceTimersByTimeAsync(10_000);
  const settled = reads();
  expect(serverEmailSends()).toEqual([]);
  await vi.advanceTimersByTimeAsync(59_000);
  expect(reads()).toBe(settled);
});

it('reads on journal changes without polling before server admission', async () => {
  vi.mocked(readPendingEmailSends).mockResolvedValue(nothingPending);
  setServerSendSession('owner');
  await vi.advanceTimersByTimeAsync(10_000);
  const idle = reads();
  vi.mocked(readEmailSendIntents).mockResolvedValue([
    {} as Awaited<ReturnType<typeof readEmailSendIntents>>[number],
  ]);
  journalChanged();
  await vi.advanceTimersByTimeAsync(0);
  expect(reads()).toBe(idle + 1);
  await vi.advanceTimersByTimeAsync(30_000);
  expect(reads()).toBe(idle + 1);
  vi.mocked(readEmailSendIntents).mockResolvedValue([]);
  journalChanged();
  await vi.advanceTimersByTimeAsync(0);
  const retired = reads();
  expect(retired).toBe(idle + 2);
  await vi.advanceTimersByTimeAsync(59_000);
  expect(reads()).toBe(retired);
});

it('does not read when only drafts change in the journal', async () => {
  vi.mocked(readPendingEmailSends).mockResolvedValue(nothingPending);
  setServerSendSession('owner');
  await vi.advanceTimersByTimeAsync(10_000);
  const idle = reads();
  journalChanged();
  journalChanged();
  await vi.advanceTimersByTimeAsync(5_000);
  expect(reads()).toBe(idle);
});

it('stops polling while hidden and refreshes when a received change becomes visible', async () => {
  vi.mocked(readPendingEmailSends).mockResolvedValue(withStatus('SENDING'));
  setServerSendSession('owner');
  await vi.advanceTimersByTimeAsync(10_000);
  show('hidden');
  const hidden = reads();
  await vi.advanceTimersByTimeAsync(600_000);
  expect(reads()).toBe(hidden);

  vi.mocked(readPendingEmailSends).mockResolvedValue(nothingPending);
  receiveGatewayFrame('pending_email_sends_changed');
  await vi.advanceTimersByTimeAsync(0);
  expect(reads()).toBe(hidden);

  show('visible');
  await vi.advanceTimersByTimeAsync(0);
  expect(reads()).toBe(hidden + 1);
  expect(serverEmailSends()).toEqual([]);
  await vi.advanceTimersByTimeAsync(60_000);
  expect(reads()).toBe(hidden + 1);
});

it('ignores unrelated events and idle visibility changes', async () => {
  vi.mocked(readPendingEmailSends).mockResolvedValue(nothingPending);
  setServerSendSession('owner');
  await vi.advanceTimersByTimeAsync(0);

  receiveGatewayFrame('calendar_refresh');
  show('hidden');
  show('visible');
  await vi.advanceTimersByTimeAsync(60_000);
  expect(reads()).toBe(1);
});

it('does not poll when the journal cannot be read', async () => {
  vi.mocked(readPendingEmailSends).mockResolvedValue(nothingPending);
  vi.mocked(readEmailSendIntents).mockRejectedValue(new Error('no storage'));
  setServerSendSession('owner');
  await vi.advanceTimersByTimeAsync(60_000);
  expect(reads()).toBe(1);
});

it('recovers a failed baseline on gateway open without polling idle', async () => {
  vi.mocked(readPendingEmailSends).mockRejectedValueOnce(new Error('offline'));
  vi.mocked(readPendingEmailSends).mockResolvedValue(nothingPending);
  setServerSendSession('owner');
  await vi.advanceTimersByTimeAsync(60_000);
  expect(reads()).toBe(1);
  expect(serverEmailSendsError()).toBeDefined();

  openGateway();
  await vi.advanceTimersByTimeAsync(0);
  expect(reads()).toBe(2);
  expect(serverEmailSendsError()).toBeUndefined();
});

it('reads after a push that arrived during an in-flight read', async () => {
  const slow = Promise.withResolvers<PendingEmailSendsQuery['user']>();
  vi.mocked(readPendingEmailSends)
    .mockImplementationOnce(() => slow.promise)
    .mockResolvedValue(nothingPending);
  setServerSendSession('owner');
  await vi.advanceTimersByTimeAsync(0);

  receiveGatewayFrame('pending_email_sends_changed');
  receiveGatewayFrame('pending_email_sends_changed');
  await vi.advanceTimersByTimeAsync(1_000);
  slow.resolve(pending);
  await vi.advanceTimersByTimeAsync(0);
  expect(reads()).toBe(2);
  expect(serverEmailSends()).toEqual([]);
});

it('starts fallback polling only once a scheduled send comes due', async () => {
  const due = Date.now() + 150_000;
  vi.mocked(readPendingEmailSends).mockResolvedValue(
    withStatus('ACCEPTED', new Date(due).toISOString())
  );
  setServerSendSession('owner');

  await vi.advanceTimersByTimeAsync(149_999);
  expect(reads()).toBe(1);
  await vi.advanceTimersByTimeAsync(1);
  expect(reads()).toBe(2);
  await vi.advanceTimersByTimeAsync(20_000);
  expect(reads()).toBe(4);
});

it('unsubscribes the account observer from the gateway', async () => {
  setServerSendSession('owner');
  await vi.advanceTimersByTimeAsync(0);
  const listeners = gateway.addEventListener.mock.calls;

  setServerSendSession(undefined);
  expect(gateway.removeEventListener.mock.calls).toEqual(listeners);
});

it('reads again after a read that was in flight when a send was queued', async () => {
  vi.mocked(readPendingEmailSends).mockResolvedValue(nothingPending);
  setServerSendSession('owner');
  await vi.advanceTimersByTimeAsync(10_000);
  const slow = Promise.withResolvers<PendingEmailSendsQuery['user']>();
  vi.mocked(readPendingEmailSends).mockImplementationOnce(() => slow.promise);
  const stale = refreshServerEmailSends();
  await vi.advanceTimersByTimeAsync(0);
  const inFlight = reads();
  vi.mocked(readEmailSendIntents).mockResolvedValue([
    {} as Awaited<ReturnType<typeof readEmailSendIntents>>[number],
  ]);
  vi.mocked(readPendingEmailSends).mockResolvedValue(withStatus('ACCEPTED'));
  journalChanged();
  await vi.advanceTimersByTimeAsync(0);
  expect(reads()).toBe(inFlight);
  slow.resolve(nothingPending);
  await stale;
  await vi.advanceTimersByTimeAsync(0);
  expect(reads()).toBe(inFlight + 1);
  expect(serverEmailSends()).toHaveLength(1);
});
