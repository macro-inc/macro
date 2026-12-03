import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { useStopCallRecordingMutation } from '@queries/call/call';
import { useCallContext } from '../CallContext';
import { createActiveCallRecording } from './create-active-call-recording';

/** The active call's recording, wired to the call and the server. */
export function useActiveCallRecording() {
  const callCtx = useCallContext();
  const mutation = useStopCallRecordingMutation();

  return createActiveCallRecording({
    activeCallId: callCtx.activeCallId,
    isRecordingStopped: callCtx.isRecordingStopped,
    setRecordingStopped: callCtx.setRecordingStopped,
    isStopping: () => mutation.isPending,
    stopRecording: (callId) => mutation.mutateAsync(callId),
    onStopFailed: () => toast.failure(t('calls.stopRecordingFailed')),
  });
}
