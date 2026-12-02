// @vitest-environment jsdom
import { createRoot, createSignal } from 'solid-js';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { useActiveCallRecording } from '../primitives/use-active-call-recording';

const mocks = vi.hoisted(() => ({
  context: undefined as unknown,
  mutate: vi.fn(),
  pending: false,
  failure: vi.fn(),
}));

vi.mock('../CallContext', () => ({ useCallContext: () => mocks.context }));
vi.mock('@queries/call/call', () => ({
  useStopCallRecordingMutation: () => ({
    mutateAsync: mocks.mutate,
    get isPending() {
      return mocks.pending;
    },
  }),
}));
vi.mock('@core/component/Toast/Toast', () => ({
  toast: { failure: mocks.failure },
}));

function joinCall(callId: string | null = 'call-1') {
  const [activeCallId, setActiveCallId] = createSignal(callId);
  const [stopped, setStopped] = createSignal(false);
  mocks.context = {
    activeCallId,
    isRecordingStopped: stopped,
    setRecordingStopped: setStopped,
  };
  const recording = createRoot(() => useActiveCallRecording());
  return { recording, setActiveCallId };
}

beforeEach(() => {
  vi.clearAllMocks();
  mocks.pending = false;
  mocks.mutate.mockResolvedValue(undefined);
});

describe('active call recording', () => {
  it('stops the active call once and reports it stopped', async () => {
    const { recording } = joinCall();
    expect(recording.stopped()).toBe(false);

    await recording.stop();
    expect(mocks.mutate).toHaveBeenCalledWith('call-1');
    expect(recording.stopped()).toBe(true);

    await recording.stop();
    expect(mocks.mutate).toHaveBeenCalledOnce();
  });

  it('stops nothing outside a call', async () => {
    const { recording } = joinCall(null);
    await recording.stop();
    expect(mocks.mutate).not.toHaveBeenCalled();
  });

  it('says a stop failed and lets it be tried again', async () => {
    mocks.mutate.mockRejectedValueOnce(new Error('recording service down'));
    const { recording } = joinCall();

    await recording.stop();
    expect(mocks.failure).toHaveBeenCalledWith(
      'Couldn’t stop the recording. Try again.'
    );
    expect(recording.stopped()).toBe(false);

    await recording.stop();
    expect(mocks.mutate).toHaveBeenCalledTimes(2);
    expect(recording.stopped()).toBe(true);
  });

  it('ignores a press while a stop is on its way', async () => {
    mocks.pending = true;
    const { recording } = joinCall();
    await recording.stop();
    expect(mocks.mutate).not.toHaveBeenCalled();
  });

  it('keeps a late answer from marking the next call stopped', async () => {
    const answer = Promise.withResolvers<undefined>();
    mocks.mutate.mockReturnValueOnce(answer.promise);
    const { recording, setActiveCallId } = joinCall();

    const stopping = recording.stop();
    setActiveCallId('call-2');
    answer.resolve(undefined);
    await stopping;
    expect(recording.stopped()).toBe(false);
  });
});
