import { useMeetingSessionOwnerOptional } from '@app/features/meetings/context/meeting-session-owner';
import { Telemetry } from '@macro-inc/observability';
import { useCallContextOptional } from '../CallContext';
import { meetingCallIdOfNativeCallKey } from '../native-call-key';
import { useMaybeNativeCallState } from '../native-call-state';

/**
 * Leaving the active call through the owner of its media session: a meeting
 * page's session, or the channel call's lifecycle, which also cancels a join
 * still under way. Needs no router, so the recording notice, which renders
 * outside it, leaves the same way.
 */
export function useLeaveActiveCall() {
  const call = useCallContextOptional();
  const meetings = useMeetingSessionOwnerOptional();
  const meeting = () => meetings?.forCall(call?.activeCallId() ?? null);
  // A native meeting call outlives its page when the web view reloads; with
  // no session to own it, Leave still ends it.
  const nativeCall = useMaybeNativeCallState();
  const orphanedNativeMeeting = () => {
    const key = nativeCall?.activeChannelId();
    const callId = key ? meetingCallIdOfNativeCallKey(key) : undefined;
    if (!callId || meeting()) return false;
    // A meeting still joining owns the call before it reports it.
    return !meetings?.isJoining(callId);
  };
  const channelActive = () => {
    if (!call) return false;
    const state = call.callLifecycle.getState();
    return (
      state.t === 'active' && state.call.channelId === call.activeChannelId()
    );
  };
  // The lifecycle's leave also cancels a join of this channel still under
  // way, so a Disconnect pressed while it connects isn't lost.
  const channelJoining = () => {
    if (!call) return false;
    const state = call.callLifecycle.getState();
    return (
      state.t === 'joining' &&
      state.request.channelId === call.activeChannelId()
    );
  };
  const canLeave = () =>
    !!meeting() || channelActive() || orphanedNativeMeeting();
  const leave = async () => {
    if (!call) return;
    const orphaned = orphanedNativeMeeting();
    const active = meeting();
    const channelId = call.activeChannelId();
    const channelLeavable = channelActive() || channelJoining();
    if (!orphaned && !active && (!channelId || !channelLeavable)) return;
    await Telemetry.span('call.leave', async (span) => {
      const callId = call.activeCallId();
      if (callId) span.setAttr('call.id', callId);
      span.setAttr('call.leave.orphaned', orphaned);
      let ended = false;
      if (orphaned) await call.meetingSession.disconnect();
      else if (active) ended = (await active.leave())?.callEnded ?? false;
      else if (channelId)
        ended = (await call.callLifecycle.leave(channelId))?.callEnded ?? false;
      else return;
      span.setAttr('call.leave.ended', ended);
    });
  };
  return { meeting, canLeave, leave };
}
