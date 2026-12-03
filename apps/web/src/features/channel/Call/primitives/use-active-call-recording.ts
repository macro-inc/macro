import { t } from '@app/lib/i18n';
import { toast } from '@core/component/Toast/Toast';
import { useStopCallRecordingMutation } from '@queries/call/call';
import { ResultAsync } from 'neverthrow';
import { useCallContext } from '../CallContext';

/**
 * The active call's recording. `stop` stops it for everyone, and the call
 * cannot record again. The stopped state turns off only when a stop turns out
 * unfinished, so it can be pressed again.
 */
export function useActiveCallRecording() {
  const callCtx = useCallContext();
  const mutation = useStopCallRecordingMutation();

  const stop = async () => {
    const callId = callCtx.activeCallId();
    if (!callId || callCtx.isRecordingStopped() || mutation.isPending) return;
    const result = await ResultAsync.fromPromise(
      mutation.mutateAsync(callId),
      () => ({ kind: 'stop-failed' as const })
    );
    if (result.isErr()) {
      toast.failure(t('calls.stopRecordingFailed'));
      return;
    }
    // A reply for a call the user has since left must not mark the next one.
    if (callCtx.activeCallId() === callId) callCtx.setRecordingStopped(true);
  };

  return {
    stopped: callCtx.isRecordingStopped,
    stop,
  };
}
