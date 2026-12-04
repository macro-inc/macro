import { analytics } from '@app/lib/analytics';
import { fireAndForget } from '@core/util/fireAndForget';
import { createEffect, createSignal, on } from 'solid-js';
import { useCallContext } from '../CallContext';
import { RecordingConsentNotice } from '../components/RecordingConsentNotice';
import { useLeaveActiveCall } from '../primitives/use-leave-active-call';
import { useCallFullscreenOptional } from './call-fullscreen-host';

/**
 * Shows the call's recording notice wherever the call is open. Join agrees
 * and publishes the participant's join defaults; Disconnect leaves the call
 * the way its Leave button does, for channel calls and meeting links alike.
 */
export function RecordingConsentHost() {
  const call = useCallContext();
  const leaver = useLeaveActiveCall();
  const presentation = useCallFullscreenOptional();
  const [disconnecting, setDisconnecting] = createSignal(false);

  // The notice renders in the page, which browser full screen hides; leave
  // full screen so a re-opened notice is never an invisible modal.
  createEffect(
    on(
      () => call.recordingNoticeOpen(),
      (open) => {
        if (!open || !presentation?.fullscreen.active()) return;
        fireAndForget(presentation.fullscreen.exit(), 'call-fullscreen');
      }
    )
  );

  const disconnect = async () => {
    if (disconnecting()) return;
    setDisconnecting(true);
    analytics.track('call_action', {
      action: 'recording_disconnected',
      channelId: call.activeChannelId() ?? '',
      callId: call.activeCallId() ?? undefined,
    });
    try {
      await leaver.leave();
    } finally {
      setDisconnecting(false);
    }
  };

  return (
    <RecordingConsentNotice
      open={call.recordingNoticeOpen()}
      disconnecting={disconnecting()}
      onJoin={() =>
        fireAndForget(call.consentToRecording(), 'call-recording-consent')
      }
      onDisconnect={() =>
        fireAndForget(disconnect(), 'call-recording-disconnect')
      }
    />
  );
}
