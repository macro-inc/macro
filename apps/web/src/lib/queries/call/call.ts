import { toast } from '@core/component/Toast/Toast';
import { ENABLE_CALLS } from '@core/constant/featureFlags';
import { fireAndForget } from '@core/util/fireAndForget';
import { ThrownResultError, throwOnErr } from '@core/util/result';
import { Telemetry } from '@macro-inc/observability';
import { queryClient } from '@queries/client';
import { type CallRecord, callServiceClient } from '@service-call/client';
import type { ActiveCallSummary } from '@service-storage/generated/schemas/activeCallSummary';
import type { CallActiveResponse } from '@service-storage/generated/schemas/callActiveResponse';
import type { SharePermissionV2 } from '@service-storage/generated/schemas/sharePermissionV2';
import type { UpdateSharePermissionRequestV2 } from '@service-storage/generated/schemas/updateSharePermissionRequestV2';
import { queryOptions, useMutation, useQuery } from '@tanstack/solid-query';
import type { Accessor } from 'solid-js';
import { updateEntitySharePolicy } from '../storage/entity-mutations';
import { callKeys } from './keys';

function activeCallQueryOptions(channelId: string) {
  return queryOptions({
    queryKey: callKeys.active(channelId).queryKey,
    queryFn: () => fetchActiveCall(channelId),
    placeholderData: null,
    refetchInterval: 15_000,
  });
}

export function useActiveCallQuery(channelId: Accessor<string>) {
  return useQuery(() => activeCallQueryOptions(channelId()));
}

/** Fresh lookups resolve channel-only joins and verify recovery targets. */
export function fetchActiveCall(channelId: string) {
  return throwOnErr(() => callServiceClient.checkActiveCall(channelId));
}

/** Only explicit Start actions may create a call. */
export function requestStartCallToken(channelId: string) {
  return throwOnErr(() => callServiceClient.getOrCreateCall(channelId));
}

/** Each join attempt is bound to one session, including retries. */
export function requestCallToken(callId: string) {
  return throwOnErr(() => callServiceClient.joinCall(callId));
}

/**
 * The call's owner stops recording and transcribing the rest of a live call.
 * Its record then says where the recording ends.
 */
export async function stopCallRecording(callId: string) {
  const result = await callServiceClient.stopCallRecording(callId);
  if (result.isOk()) {
    queryClient.invalidateQueries({
      queryKey: callKeys.record(callId).queryKey,
    });
  }
  return result;
}

/**
 * The call's owner resumes a live call's stopped recording; its record then
 * lists the recorded parts.
 */
export async function resumeCallRecording(callId: string) {
  const result = await callServiceClient.resumeCallRecording(callId);
  if (result.isOk()) {
    queryClient.invalidateQueries({
      queryKey: callKeys.record(callId).queryKey,
    });
  }
  return result;
}

/**
 * Declines this ringing call for the user so their other devices stop ringing.
 * Bound to `callId` so a stale incoming-call UI cannot decline a replacement
 * call. Nothing to cache: the call stays active for other members, and the
 * caller's own ring is already dismissed locally.
 */
export function declineCall(callId: string) {
  return throwOnErr(() => callServiceClient.declineCall(callId));
}

/**
 * All active calls in channels the user is a member of, newest first. One
 * request app-wide; the websocket call_started/call_ended handlers keep it
 * live and a gateway reconnect reads it again
 * (`useRefreshActiveCallsOnReconnect`), so nothing polls it.
 */
export function useActiveCallsQuery() {
  return useQuery(activeCallsQueryOptions);
}

function fetchActiveCalls() {
  return throwOnErr(() => callServiceClient.getActiveCalls());
}

function activeCallsQueryOptions() {
  return queryOptions({
    queryKey: callKeys.allActive.queryKey,
    queryFn: fetchActiveCalls,
    placeholderData: [] as ActiveCallSummary[],
    enabled: ENABLE_CALLS,
  });
}

export function setActiveCallStartedCache(call: CallActiveResponse) {
  queryClient.setQueryData<CallActiveResponse | null>(
    callKeys.active(call.channelId).queryKey,
    call
  );

  queryClient.setQueryData<ActiveCallSummary[]>(
    callKeys.allActive.queryKey,
    (prev) => {
      if (!prev) return prev;
      const withoutDuplicate = prev.filter(
        (activeCall) =>
          activeCall.callId !== call.callId &&
          activeCall.channelId !== call.channelId
      );
      // The websocket event carries no count; the creator is in the call.
      return [{ ...call, participantCount: 1 }, ...withoutDuplicate].sort(
        (a, b) =>
          new Date(b.createdAt).getTime() - new Date(a.createdAt).getTime()
      );
    }
  );
}

export function setActiveCallEndedCache(params: {
  callId: string;
  channelId: string;
}) {
  queryClient.setQueryData<CallActiveResponse | null>(
    callKeys.active(params.channelId).queryKey,
    null
  );

  queryClient.setQueryData<ActiveCallSummary[]>(
    callKeys.allActive.queryKey,
    (prev) =>
      prev?.filter(
        (call) =>
          call.callId !== params.callId && call.channelId !== params.channelId
      )
  );
}

export function invalidateActiveCallQueries() {
  return queryClient.invalidateQueries({ queryKey: callKeys.active._def });
}

function _useJoinCallMutation() {
  return useMutation(() => ({
    gcTime: 0,
    mutationFn: async (channelId: string) =>
      await throwOnErr(() => callServiceClient.getOrCreateCall(channelId)),
    onSuccess() {
      fireAndForget(invalidateActiveCallQueries(), 'call-membership');
    },
    onError(error: Error) {
      if (
        error instanceof ThrownResultError &&
        error.errors[0]?.code === 'CONFLICT'
      ) {
        toast.alert("You're already in another call", {
          subtext: 'Leave your current call before joining a new one.',
        });
        return;
      }
      toast.failure('Failed to join call');
      console.error('failed to join call', error);
    },
  }));
}

function isNotFoundResultError(error: unknown) {
  return (
    error instanceof ThrownResultError &&
    error.errors.some((err) => err.code === 'NOT_FOUND')
  );
}

/**
 * Refetches the record of the channel's call after the user leaves it, even
 * while unmounted, so the Call tab doesn't list them in the call. Runs before
 * the active-call invalidation, whose refetch may clear the call id.
 */
export function refetchLeftCallRecord(channelId: string) {
  const callId = queryClient.getQueryData<CallActiveResponse | null>(
    callKeys.active(channelId).queryKey
  )?.callId;
  if (!callId) return;
  queryClient.invalidateQueries({
    queryKey: callKeys.record(callId).queryKey,
    refetchType: 'all',
  });
}

export function useLeaveCallMutation() {
  return useMutation(() => ({
    gcTime: 0,
    mutationFn: async (channelId: string) => {
      try {
        return await throwOnErr(() => callServiceClient.leaveCall(channelId));
      } catch (error) {
        // Leaving a call should be idempotent. If LiveKit/server cleanup already
        // removed us, the UI should still finish disconnecting instead of
        // surfacing a noisy "Resource not found" control failure.
        if (isNotFoundResultError(error)) return undefined;
        throw error;
      }
    },
    onSuccess(_result, channelId) {
      refetchLeftCallRecord(channelId);
      fireAndForget(invalidateActiveCallQueries(), 'call-membership');
    },
    onError(error: Error) {
      console.error('failed to leave call', error);
    },
  }));
}

function callRecordQueryOptions(callId: string) {
  return queryOptions({
    queryKey: callKeys.record(callId).queryKey,
    queryFn: async () =>
      await throwOnErr(() => callServiceClient.getCallRecord(callId)),
    // The call block's load() primes this cache; a stale time keeps that
    // primed record from triggering an immediate duplicate fetch on mount.
    // Mutations still invalidate, so sharing edits stay reactive.
    staleTime: 60_000,
    enabled: callId.length > 0,
  });
}

export function useCallRecordQuery(callId: Accessor<string>) {
  return useQuery(() => callRecordQueryOptions(callId()));
}

function liveCallRecordQueryOptions(callId: string) {
  return queryOptions({
    ...callRecordQueryOptions(callId),
    staleTime: 0,
    refetchOnWindowFocus: true,
  });
}

// A token write and its RTC webhook can produce back-to-back frames. Group
// them before fetching the record, which includes the transcript.
const RECORD_REFRESH_WINDOW_MS = 500;
const recordRefreshes = new WeakMap<
  object,
  { dirty: boolean; traceparent?: string; promise: Promise<void> }
>();

/** Refresh the addressed record once any older read has finished. */
export async function refreshLiveCallRecord(
  callId: string,
  traceparent?: string
) {
  const filters = { queryKey: callKeys.record(callId).queryKey, exact: true };
  const cache = queryClient.getQueryCache();
  const query = cache.find(filters);
  if (!query) return;

  const pending = recordRefreshes.get(query);
  if (pending) {
    pending.dirty = true;
    pending.traceparent = traceparent ?? pending.traceparent;
    return pending.promise;
  }

  const refresh = { dirty: true, traceparent, promise: Promise.resolve() };
  recordRefreshes.set(query, refresh);
  refresh.promise = (async () => {
    try {
      while (refresh.dirty) {
        await new Promise((resolve) =>
          setTimeout(resolve, RECORD_REFRESH_WINDOW_MS)
        );
        // Imperative readers use the result to decide whether to stop ringing.
        // Let them finish even if no record observer is mounted.
        await query.promise?.catch(() => undefined);
        if (cache.find(filters) !== query) return;

        const parent = refresh.traceparent;
        refresh.dirty = false;
        refresh.traceparent = undefined;
        const invalidate = () =>
          queryClient.invalidateQueries(filters, { cancelRefetch: false });
        if (parent) {
          await Telemetry.remoteContext(parent).run(() =>
            Telemetry.span('call.record.refresh', invalidate)
          );
        } else {
          await invalidate();
        }
      }
    } finally {
      recordRefreshes.delete(query);
    }
  })();
  return refresh.promise;
}

/** Rebaseline mounted live records when the gateway opens a new socket. */
export async function refreshObservedLiveCallRecords() {
  const queries = queryClient.getQueryCache().findAll({
    queryKey: callKeys.record._def,
    type: 'active',
  });
  await Promise.all(
    queries.map((query) => {
      const callId = query.queryKey[2];
      if (
        typeof callId === 'string' &&
        queryClient.getQueryData<CallRecord>(query.queryKey)?.isActive !== false
      ) {
        return refreshLiveCallRecord(callId);
      }
    })
  );
}

/** The call record with current participants, for presence in a live call. */
export function useLiveCallRecordQuery(callId: Accessor<string>) {
  return useQuery(() => liveCallRecordQueryOptions(callId()));
}

export function fetchCallRecord(
  callId: string,
  staleTimeMs: number
): Promise<CallRecord> {
  return queryClient.fetchQuery({
    queryKey: callKeys.record(callId).queryKey,
    queryFn: async () =>
      await throwOnErr(() => callServiceClient.getCallRecord(callId)),
    staleTime: staleTimeMs,
  });
}

/**
 * Whether a call can be shared with its creator's team: channel calls and
 * calls imported from another provider (Granola and others) can; standalone
 * Macro calls never enter team memory.
 */
export function isCallTeamShareable(record: CallRecord): boolean {
  return record.channelId != null || record.source != null;
}

/**
 * Whether a call is shared with its creator's team: the pending toggle while
 * the call is live, the canonical `view` grant once it is archived.
 */
export function isCallSharedWithTeam(record: CallRecord): boolean {
  return isCallTeamShareable(record) && record.shareWithTeam;
}

export function sharePermissionFromCallRecord(
  record: CallRecord
): SharePermissionV2 {
  return {
    id: record.callId,
    owner: record.createdBy,
    teamShareAccessLevel: isCallSharedWithTeam(record) ? 'view' : null,
  };
}

export function fetchCallSharePermission(callId: string) {
  return callServiceClient.getCallSharePermissions(callId);
}

/** The `sharePermission` patch that shares a call with the team, or revokes it. */
export function buildCallTeamSharePayload(
  shared: boolean
): Pick<UpdateSharePermissionRequestV2, 'teamShareAccessLevel'> {
  return { teamShareAccessLevel: shared ? 'view' : null };
}

export function updateCallTeamShare(callId: string, shared: boolean) {
  return updateEntitySharePolicy(
    'call',
    callId,
    buildCallTeamSharePayload(shared)
  );
}

function patchCachedCallTeamShare(
  record: CallRecord,
  shared: boolean
): CallRecord {
  if (!isCallTeamShareable(record)) {
    return { ...record, shareWithTeam: false, teamShareAccessLevel: null };
  }
  return {
    ...record,
    shareWithTeam: shared,
    teamShareAccessLevel: record.isActive
      ? record.teamShareAccessLevel
      : buildCallTeamSharePayload(shared).teamShareAccessLevel,
  };
}

export function setCallRecordTeamShareCache(callId: string, shared: boolean) {
  const queryKey = callKeys.record(callId).queryKey;
  // Drop in-flight GETs so a slower record response cannot overwrite this write.
  queryClient.cancelQueries({ queryKey });
  queryClient.setQueryData<CallRecord>(queryKey, (prev) =>
    prev ? patchCachedCallTeamShare(prev, shared) : prev
  );
}

function invalidateCallRecord(callId: string) {
  queryClient.invalidateQueries({
    queryKey: callKeys.record(callId).queryKey,
  });
}

/**
 * Flip the live call's share-with-team toggle. Any participant with edit
 * access may do this; the toggle is applied as canonical team sharing when
 * the call is archived.
 */
export function useToggleShareWithTeamMutation() {
  return useMutation(() => ({
    gcTime: 0,
    mutationFn: (callId: string) =>
      throwOnErr(() => callServiceClient.toggleShareWithTeam(callId)),
    onSuccess(newValue, callId) {
      setCallRecordTeamShareCache(callId, newValue);
      invalidateCallRecord(callId);
    },
    onError(error: Error) {
      console.error('failed to toggle share with team', error);
    },
  }));
}

/**
 * Share an archived call with the creator's team, or revoke it. Only the
 * creator may change this; the backend answers 403 otherwise.
 */
export function useSetCallRecordTeamShareMutation() {
  return useMutation(() => ({
    gcTime: 0,
    mutationFn: async (params: { callId: string; shared: boolean }) => {
      await throwOnErr(() => updateCallTeamShare(params.callId, params.shared));
      return params;
    },
    onSuccess({ callId, shared }) {
      setCallRecordTeamShareCache(callId, shared);
      invalidateCallRecord(callId);
    },
    onError(error: Error) {
      console.error('failed to update call team sharing', error);
    },
  }));
}
