import { fireAndForget } from '@core/util/fireAndForget';
import { createEffect, on } from 'solid-js';
import type { CallState } from '../CallContext';
import { RecordingConsentNotice } from '../components/RecordingConsentNotice';
import { useCallFullscreenOptional } from './call-fullscreen-host';

/** Shows the call's recording notice wherever the call is open. */
export function RecordingConsentHost(props: {
  call: Pick<
    CallState,
    'recordingNoticeOpen' | 'consentToRecording' | 'declineRecording'
  >;
}) {
  const presentation = useCallFullscreenOptional();

  // The notice renders in the page, which browser full screen hides; leave
  // full screen so a re-opened notice is never an invisible modal.
  createEffect(
    on(
      () => props.call.recordingNoticeOpen(),
      (open) => {
        if (!open || !presentation?.fullscreen.active()) return;
        fireAndForget(presentation.fullscreen.exit(), 'call-fullscreen');
      }
    )
  );

  return (
    <RecordingConsentNotice
      open={props.call.recordingNoticeOpen()}
      onConsent={() =>
        fireAndForget(props.call.consentToRecording(), 'call-recording-consent')
      }
      onDecline={props.call.declineRecording}
    />
  );
}
