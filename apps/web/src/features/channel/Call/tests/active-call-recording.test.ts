import { describe, expect, it } from 'vitest';
import { createActiveCallRecording } from '../primitives/create-active-call-recording';

function joinCall(
  options: {
    stopping?: boolean;
    answer?: (callId: string) => Promise<unknown>;
  } = {}
) {
  let activeCallId = 'call-1';
  let stopped = false;
  let failures = 0;
  const stopsSent: string[] = [];
  const recording = createActiveCallRecording({
    activeCallId: () => activeCallId,
    isRecordingStopped: () => stopped,
    setRecordingStopped: (value) => {
      stopped = value;
    },
    isStopping: () => options.stopping ?? false,
    stopRecording: (callId) => {
      stopsSent.push(callId);
      return options.answer?.(callId) ?? Promise.resolve();
    },
    onStopFailed: () => {
      failures += 1;
    },
  });
  return {
    recording,
    stopsSent,
    failures: () => failures,
    moveTo: (callId: string) => {
      activeCallId = callId;
    },
  };
}

describe('active call recording', () => {
  it('stops the active call once and reports it stopped', async () => {
    const call = joinCall();
    expect(call.recording.stopped()).toBe(false);

    await call.recording.stop();
    expect(call.stopsSent).toEqual(['call-1']);
    expect(call.recording.stopped()).toBe(true);

    await call.recording.stop();
    expect(call.stopsSent).toEqual(['call-1']);
  });

  it('reports a failed stop and lets it be tried again', async () => {
    let attempts = 0;
    const call = joinCall({
      answer: () => {
        attempts += 1;
        return attempts === 1
          ? Promise.reject(new Error('recording service down'))
          : Promise.resolve();
      },
    });

    await call.recording.stop();
    expect(call.failures()).toBe(1);
    expect(call.recording.stopped()).toBe(false);

    await call.recording.stop();
    expect(call.stopsSent).toEqual(['call-1', 'call-1']);
    expect(call.recording.stopped()).toBe(true);
  });

  it('ignores a press while a stop is on its way', async () => {
    const call = joinCall({ stopping: true });
    await call.recording.stop();
    expect(call.stopsSent).toEqual([]);
  });

  it('keeps a late answer from marking the next call stopped', async () => {
    const answer = Promise.withResolvers<undefined>();
    const call = joinCall({ answer: () => answer.promise });

    const stopping = call.recording.stop();
    call.moveTo('call-2');
    answer.resolve(undefined);
    await stopping;
    expect(call.recording.stopped()).toBe(false);
  });
});
