import { queryClient } from '@queries/client';
import type { CallRecord } from '@service-storage/generated/schemas/callRecord';
import { QueryObserver } from '@tanstack/solid-query';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { refreshLiveCallRecord, refreshObservedLiveCallRecords } from './call';
import { callKeys } from './keys';

vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return { queryClient: new QueryClient() };
});
vi.mock('@core/component/Toast/Toast', () => ({ toast: {} }));
vi.mock('@core/constant/featureFlags', () => ({ ENABLE_CALLS: true }));
vi.mock('@service-call/client', () => ({ callServiceClient: {} }));
vi.mock('../storage/entity-mutations', () => ({
  updateEntitySharePolicy: vi.fn(),
}));

const record = (over: Partial<CallRecord>): CallRecord => ({
  callId: 'call-1',
  channelId: 'channel-1',
  discussion: { kind: 'call_chat', call_id: 'call-1' },
  createdBy: 'macro|call-owner@example.test',
  isActive: false,
  participants: [],
  guests: [],
  roomName: 'room',
  startedAt: '2026-08-21T09:00:00.000Z',
  transcript: [],
  teamShareAccessLevel: null,
  shareWithTeam: false,
  recordingEnabled: true,
  recordingParts: [],
  ...over,
});
describe('refreshLiveCallRecord', () => {
  beforeEach(() => {
    queryClient.clear();
  });

  it('preserves an imperative read without an observer', async () => {
    const queryKey = callKeys.record('call-1').queryKey;
    const response = Promise.withResolvers<CallRecord>();
    const fetch = queryClient.fetchQuery({
      queryKey,
      queryFn: () => response.promise,
    });
    const refresh = refreshLiveCallRecord('call-1');

    response.resolve(record({ isActive: true }));
    await expect(fetch).resolves.toMatchObject({ isActive: true });
    await refresh;
    expect(queryClient.getQueryState(queryKey)?.isInvalidated).toBe(true);
  });

  it('refreshes a mounted record once after a burst that predates its response', async () => {
    const queryKey = callKeys.record('call-1').queryKey;
    const response = Promise.withResolvers<CallRecord>();
    const queryFn = vi
      .fn()
      .mockReturnValueOnce(response.promise)
      .mockResolvedValue(record({ isActive: true }));
    const stop = new QueryObserver(queryClient, {
      queryKey,
      queryFn,
    }).subscribe(() => {});
    try {
      const refreshes = [
        refreshLiveCallRecord('call-1'),
        refreshLiveCallRecord('call-1'),
      ];
      await Promise.resolve();
      expect(queryFn).toHaveBeenCalledTimes(1);
      response.resolve(record({ isActive: true }));
      await Promise.all(refreshes);
      expect(queryFn).toHaveBeenCalledTimes(2);
    } finally {
      stop();
    }
  });

  it('groups closely spaced departures for a settled record into one read', async () => {
    const queryKey = callKeys.record('call-1').queryKey;
    const queryFn = vi.fn(() => record({ isActive: true }));
    await queryClient.fetchQuery({ queryKey, queryFn });
    const stop = new QueryObserver(queryClient, {
      queryKey,
      queryFn,
      staleTime: Infinity,
    }).subscribe(() => {});

    vi.useFakeTimers();
    try {
      const first = refreshLiveCallRecord('call-1');
      await vi.advanceTimersByTimeAsync(100);
      const second = refreshLiveCallRecord('call-1');
      await vi.advanceTimersByTimeAsync(500);
      await Promise.all([first, second]);
      expect(queryFn).toHaveBeenCalledTimes(2);
    } finally {
      vi.useRealTimers();
      stop();
    }
  });

  it('rebaselines only observed live records on gateway open', async () => {
    const live = vi.fn(() => record({ isActive: true }));
    const archived = vi.fn(() => record({ callId: 'archived' }));
    const closed = vi.fn(() => record({ callId: 'closed', isActive: true }));
    await queryClient.fetchQuery({
      queryKey: callKeys.record('closed').queryKey,
      queryFn: closed,
    });
    const stopLive = new QueryObserver(queryClient, {
      queryKey: callKeys.record('call-1').queryKey,
      queryFn: live,
    }).subscribe(() => {});
    const stopArchived = new QueryObserver(queryClient, {
      queryKey: callKeys.record('archived').queryKey,
      queryFn: archived,
    }).subscribe(() => {});

    try {
      await Promise.all(
        ['call-1', 'archived'].map(
          (id) =>
            queryClient
              .getQueryCache()
              .find({ queryKey: callKeys.record(id).queryKey })?.promise
        )
      );
      await refreshObservedLiveCallRecords();
      expect(live).toHaveBeenCalledTimes(2);
      expect(archived).toHaveBeenCalledOnce();
      expect(closed).toHaveBeenCalledOnce();
    } finally {
      stopLive();
      stopArchived();
    }
  });

  it('refreshes only the active record addressed by a participant event', async () => {
    const callKey = callKeys.record('call-1').queryKey;
    const otherKey = callKeys.record('call-2').queryKey;
    const queryFn = vi.fn(() => record({ isActive: true }));
    const otherQueryFn = vi.fn(() => record({ callId: 'call-2' }));
    const stop = new QueryObserver(queryClient, {
      queryKey: callKey,
      queryFn,
    }).subscribe(() => {});
    const stopOther = new QueryObserver(queryClient, {
      queryKey: otherKey,
      queryFn: otherQueryFn,
    }).subscribe(() => {});

    try {
      await refreshLiveCallRecord('call-1');
      expect(queryFn).toHaveBeenCalledTimes(2);
      expect(otherQueryFn).toHaveBeenCalledOnce();
      expect(queryClient.getQueryData(callKey)).toMatchObject({
        isActive: true,
      });

      stop();
      await refreshLiveCallRecord('call-1');
      expect(queryFn).toHaveBeenCalledTimes(2);
      expect(queryClient.getQueryState(callKey)?.isInvalidated).toBe(true);
    } finally {
      stop();
      stopOther();
    }
  });
});
