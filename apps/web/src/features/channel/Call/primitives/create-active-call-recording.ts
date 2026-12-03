import { ResultAsync } from 'neverthrow';

/** What the active call's recording control reads and calls. */
export type ActiveCallRecordingDeps = {
  activeCallId: () => string | null;
  isRecordingStopped: () => boolean;
  setRecordingStopped: (stopped: boolean) => void;
  /** Whether a stop is already on its way to the server. */
  isStopping: () => boolean;
  stopRecording: (callId: string) => Promise<unknown>;
  onStopFailed: () => void;
};

/**
 * The active call's recording. `stop` stops it for everyone, and the call
 * cannot record again. The stopped state turns off only when a stop turns out
 * unfinished, so it can be pressed again.
 */
export function createActiveCallRecording(deps: ActiveCallRecordingDeps) {
  const stop = async () => {
    const callId = deps.activeCallId();
    if (!callId || deps.isRecordingStopped() || deps.isStopping()) return;
    const result = await ResultAsync.fromPromise(
      deps.stopRecording(callId),
      () => ({ kind: 'stop-failed' as const })
    );
    if (result.isErr()) {
      deps.onStopFailed();
      return;
    }
    // A reply for a call the user has since left must not mark the next one.
    if (deps.activeCallId() === callId) deps.setRecordingStopped(true);
  };

  return {
    stopped: deps.isRecordingStopped,
    stop,
  };
}
