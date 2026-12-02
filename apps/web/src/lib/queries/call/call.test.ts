import type { ActiveCallSummary } from '@service-storage/generated/schemas/activeCallSummary';
import type { CallActiveResponse } from '@service-storage/generated/schemas/callActiveResponse';
import { beforeEach, describe, expect, it, vi } from 'vitest';

// `call.ts` reads the app-wide query client and service client at module
// load; swap in an isolated client and stubs so the tests exercise only the
// cache-writer logic.
const callClient = vi.hoisted(() => ({
  getCallRecord: vi.fn(),
  graphqlShare: vi.fn(),
}));
vi.mock('@queries/client', async () => {
  const { QueryClient } = await import('@tanstack/solid-query');
  return { queryClient: new QueryClient() };
});
vi.mock('@service-call/client', () => ({
  callServiceClient: {
    getCallRecord: (...args: unknown[]) => callClient.getCallRecord(...args),
  },
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { alert: vi.fn(), failure: vi.fn(), success: vi.fn() },
}));
vi.mock('@core/constant/featureFlags', () => ({ ENABLE_CALLS: true }));
vi.mock('../storage/entity-mutations', () => ({
  updateEntitySharePolicy: callClient.graphqlShare,
}));

import { queryClient } from '@queries/client';
import type { CallRecord } from '@service-storage/generated/schemas/callRecord';
import {
  buildCallTeamSharePayload,
  fetchCallSharePermission,
  isCallSharedWithTeam,
  refetchLeftCallRecord,
  refreshLiveCallRecord,
  refreshObservedLiveCallRecords,
  setActiveCallEndedCache,
  setActiveCallStartedCache,
  setCallRecordTeamShareCache,
  sharePermissionFromCallRecord,
  updateCallTeamShare,
} from './call';
import { callKeys } from './keys';

const summary = (over: Partial<ActiveCallSummary>): ActiveCallSummary => ({
  callId: 'call-1',
  channelId: 'channel-1',
  createdAt: '2026-08-21T09:00:00.000Z',
  createdBy: 'macro|a@test.com',
  participantCount: 2,
  ...over,
});

const started = (over: Partial<CallActiveResponse>): CallActiveResponse => ({
  callId: 'call-new',
  channelId: 'channel-new',
  createdAt: '2026-08-21T10:00:00.000Z',
  createdBy: 'macro|b@test.com',
  ...over,
});

const allActive = () =>
  queryClient.getQueryData<ActiveCallSummary[]>(callKeys.allActive.queryKey);

describe('active call cache writers', () => {
  beforeEach(() => {
    queryClient.clear();
  });

  it('setActiveCallStartedCache upserts into the all-active list newest first', () => {
    queryClient.setQueryData(callKeys.allActive.queryKey, [summary({})]);

    setActiveCallStartedCache(started({}));

    expect(allActive()?.map((c) => c.callId)).toEqual(['call-new', 'call-1']);
    // The websocket event carries no count; the creator is in the call.
    expect(allActive()?.[0]?.participantCount).toBe(1);
    expect(
      queryClient.getQueryData(callKeys.active('channel-new').queryKey)
    ).toMatchObject({ callId: 'call-new' });
  });

  it('setActiveCallStartedCache replaces a stale entry for the same channel', () => {
    queryClient.setQueryData(callKeys.allActive.queryKey, [
      summary({ callId: 'call-stale', channelId: 'channel-new' }),
    ]);

    setActiveCallStartedCache(started({}));

    expect(allActive()?.map((c) => c.callId)).toEqual(['call-new']);
  });

  it('setActiveCallEndedCache drops the call and clears the per-channel entry', () => {
    queryClient.setQueryData(callKeys.allActive.queryKey, [
      summary({}),
      summary({ callId: 'call-2', channelId: 'channel-2' }),
    ]);
    queryClient.setQueryData(
      callKeys.active('channel-1').queryKey,
      started({ callId: 'call-1', channelId: 'channel-1' })
    );

    setActiveCallEndedCache({ callId: 'call-1', channelId: 'channel-1' });

    expect(allActive()?.map((c) => c.callId)).toEqual(['call-2']);
    expect(
      queryClient.getQueryData(callKeys.active('channel-1').queryKey)
    ).toBeNull();
  });
});

const record = (over: Partial<CallRecord>): CallRecord => ({
  callId: 'call-1',
  channelId: 'channel-1',
  discussion: { kind: 'call_chat', call_id: 'call-1' },
  createdBy: 'macro|a@test.com',
  isActive: false,
  participants: [],
  guests: [],
  roomName: 'room',
  startedAt: '2026-08-21T09:00:00.000Z',
  transcript: [],
  teamShareAccessLevel: null,
  shareWithTeam: false,
  ...over,
});

describe('call team sharing helpers', () => {
  beforeEach(() => {
    queryClient.clear();
    callClient.getCallRecord.mockReset();
    callClient.graphqlShare.mockReset();
  });

  it('never represents standalone calls as team shared, including stale record and cache values', () => {
    const standalone = record({
      channelId: null,
      shareWithTeam: true,
      teamShareAccessLevel: 'view',
    });
    expect(isCallSharedWithTeam(standalone)).toBe(false);
    expect(
      sharePermissionFromCallRecord(standalone).teamShareAccessLevel
    ).toBeNull();

    queryClient.setQueryData(
      callKeys.record(standalone.callId).queryKey,
      standalone
    );
    setCallRecordTeamShareCache(standalone.callId, true);
    expect(
      queryClient.getQueryData(callKeys.record(standalone.callId).queryKey)
    ).toMatchObject({
      shareWithTeam: false,
      teamShareAccessLevel: null,
    });
  });

  it('buildCallTeamSharePayload maps the checkbox to view or an explicit clear', () => {
    // Calls only ever share at `view`; `null` (not an omitted field) revokes.
    expect(buildCallTeamSharePayload(true)).toEqual({
      teamShareAccessLevel: 'view',
    });
    expect(buildCallTeamSharePayload(false)).toEqual({
      teamShareAccessLevel: null,
    });
  });

  it('sharePermissionFromCallRecord maps the team toggle to view or null', () => {
    expect(
      sharePermissionFromCallRecord(
        record({
          callId: 'call-live',
          createdBy: 'macro|owner@test.com',
          isActive: true,
          shareWithTeam: true,
          teamShareAccessLevel: null,
        })
      )
    ).toEqual({
      id: 'call-live',
      owner: 'macro|owner@test.com',
      teamShareAccessLevel: 'view',
    });
    expect(
      sharePermissionFromCallRecord(
        record({
          shareWithTeam: false,
          teamShareAccessLevel: null,
        })
      )
    ).toEqual({
      id: 'call-1',
      owner: 'macro|a@test.com',
      teamShareAccessLevel: null,
    });
  });

  it('fetchCallSharePermission maps a live shared call to view', async () => {
    const { ok } = await import('neverthrow');
    callClient.getCallRecord.mockResolvedValue(
      ok(
        record({
          callId: 'call-live',
          createdBy: 'macro|owner@test.com',
          isActive: true,
          shareWithTeam: true,
          teamShareAccessLevel: null,
        })
      )
    );

    const result = await fetchCallSharePermission('call-live');

    expect(callClient.getCallRecord).toHaveBeenCalledWith('call-live');
    expect(result.isOk()).toBe(true);
    if (result.isOk()) {
      expect(result.value).toEqual({
        id: 'call-live',
        owner: 'macro|owner@test.com',
        teamShareAccessLevel: 'view',
      });
    }
  });

  it('updateCallTeamShare sets view or an explicit null through the share policy', async () => {
    await updateCallTeamShare('call-1', true);
    expect(callClient.graphqlShare).toHaveBeenCalledWith('call', 'call-1', {
      teamShareAccessLevel: 'view',
    });

    await updateCallTeamShare('call-1', false);
    expect(callClient.graphqlShare).toHaveBeenCalledWith('call', 'call-1', {
      teamShareAccessLevel: null,
    });
  });

  it('isCallSharedWithTeam covers the live toggle and the archived canonical grant', () => {
    // Live: the pending toggle, no canonical level yet.
    expect(
      isCallSharedWithTeam(
        record({
          isActive: true,
          shareWithTeam: true,
          teamShareAccessLevel: null,
        })
      )
    ).toBe(true);
    // Archived: the boolean mirrors the canonical level.
    expect(
      isCallSharedWithTeam(
        record({
          isActive: false,
          shareWithTeam: true,
          teamShareAccessLevel: 'view',
        })
      )
    ).toBe(true);
    expect(
      isCallSharedWithTeam(
        record({
          isActive: false,
          shareWithTeam: false,
          teamShareAccessLevel: null,
        })
      )
    ).toBe(false);
  });

  it('setCallRecordTeamShareCache updates the level and flag together for archived calls', () => {
    const key = callKeys.record('call-1').queryKey;
    queryClient.setQueryData(key, record({}));

    setCallRecordTeamShareCache('call-1', true);
    expect(queryClient.getQueryData<CallRecord>(key)).toMatchObject({
      teamShareAccessLevel: 'view',
      shareWithTeam: true,
    });

    setCallRecordTeamShareCache('call-1', false);
    expect(queryClient.getQueryData<CallRecord>(key)).toMatchObject({
      teamShareAccessLevel: null,
      shareWithTeam: false,
    });
  });

  it('setCallRecordTeamShareCache only flips the toggle for live calls', () => {
    const key = callKeys.record('call-live').queryKey;
    queryClient.setQueryData(
      key,
      record({ callId: 'call-live', isActive: true, shareWithTeam: false })
    );

    setCallRecordTeamShareCache('call-live', true);
    expect(queryClient.getQueryData<CallRecord>(key)).toMatchObject({
      shareWithTeam: true,
      teamShareAccessLevel: null,
    });
  });

  it('setCallRecordTeamShareCache leaves an unloaded record alone', () => {
    setCallRecordTeamShareCache('missing', true);
    expect(
      queryClient.getQueryData(callKeys.record('missing').queryKey)
    ).toBeUndefined();
  });

  it('setCallRecordTeamShareCache drops a late record fetch', async () => {
    const key = callKeys.record('call-live').queryKey;
    queryClient.setQueryData(
      key,
      record({ callId: 'call-live', isActive: true, shareWithTeam: false })
    );

    let resolveFetch: (value: CallRecord) => void = () => {};
    const pending = new Promise<CallRecord>((resolve) => {
      resolveFetch = resolve;
    });
    const fetchResult = queryClient.fetchQuery({
      queryKey: key,
      staleTime: 0,
      retry: false,
      queryFn: () => pending,
    });

    setCallRecordTeamShareCache('call-live', true);
    resolveFetch(
      record({ callId: 'call-live', isActive: true, shareWithTeam: false })
    );
    await fetchResult.catch(() => undefined);

    expect(queryClient.getQueryData<CallRecord>(key)).toMatchObject({
      shareWithTeam: true,
    });
  });
});

describe('refetchLeftCallRecord', () => {
  beforeEach(() => {
    queryClient.clear();
    callClient.getCallRecord.mockReset();
  });

  it('refetches the left call record even with no mounted reader', async () => {
    const participant = {
      userId: 'macro|a@test.com',
      joinedAt: '2026-08-21T09:00:00.000Z',
    };
    queryClient.setQueryData(
      callKeys.active('channel-1').queryKey,
      started({ callId: 'call-1', channelId: 'channel-1' })
    );
    const key = callKeys.record('call-1').queryKey;
    const recordFetch = vi
      .fn<() => CallRecord>()
      .mockReturnValueOnce(
        record({
          isActive: true,
          participants: [{ ...participant, leftAt: null }],
        })
      )
      .mockReturnValueOnce(
        record({
          isActive: true,
          participants: [
            { ...participant, leftAt: '2026-08-21T09:05:00.000Z' },
          ],
        })
      );
    // Cached by a reader that has since unmounted.
    await queryClient.fetchQuery({ queryKey: key, queryFn: recordFetch });

    refetchLeftCallRecord('channel-1');

    await vi.waitFor(() =>
      expect(
        queryClient.getQueryData<CallRecord>(key)?.participants[0]?.leftAt
      ).toBe('2026-08-21T09:05:00.000Z')
    );
  });

  it('does nothing when the channel has no cached call', () => {
    refetchLeftCallRecord('channel-1');
    expect(callClient.getCallRecord).not.toHaveBeenCalled();
  });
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
    const { QueryObserver } = await import('@tanstack/solid-query');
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
    const { QueryObserver } = await import('@tanstack/solid-query');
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
    const { QueryObserver } = await import('@tanstack/solid-query');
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
    const { QueryObserver } = await import('@tanstack/solid-query');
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
