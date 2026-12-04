import type {
  CallRecordingDiscarded,
  CallRecordingResumed,
  CallRecordingStopped,
  CallTokenResponse,
} from '@service-call/client';
import { err, ok, type Result } from 'neverthrow';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import {
  createCallRecording,
  createRecordingChangeConfirm,
  type RecordingRoom,
  roomRecording,
  roomSaysRecordingStopped,
} from '../primitives/create-call-recording';
import { createRecordingConsent } from '../primitives/create-recording-consent';

const STOPPED = { callId: 'call-1', stoppedAt: '2026-07-27T18:03:00Z' };
const RESUMED = { callId: 'call-1', resumedAt: '2026-07-27T18:05:00Z' };
const DISCARDED = {
  callId: 'call-1',
  discardedAt: '2026-07-27T18:07:00Z',
  discardedBy: 'macro|owner@example.com',
};

const token = (
  recording: boolean,
  canStopRecording: boolean,
  callId = 'call-1',
  stopped: { recordingStopped: boolean; canResumeRecording: boolean } = {
    recordingStopped: false,
    canResumeRecording: false,
  }
): CallTokenResponse => ({
  callId,
  channelId: null,
  roomName: 'room-1',
  serverUrl: 'wss://example.com',
  token: 'rtc-token',
  participantId: 'macro|member@example.com',
  started: false,
  shareToken: null,
  recordingEnabled: recording,
  consentRequired: false,
  canStopRecording,
  recordingDiscarded: false,
  ...stopped,
});

/** Joining a call whose recording is stopped, as its owner or not. */
const stoppedToken = (owner: boolean) =>
  token(false, false, 'call-1', {
    recordingStopped: true,
    canResumeRecording: owner,
  });

/** A stand-in for the RTC room: its metadata and the listeners on it. */
function fakeRoom(metadata?: string) {
  const listeners = new Set<(metadata: string) => void>();
  const room: { metadata: string | undefined } & RecordingRoom = {
    metadata,
    on: (_event, listener) => listeners.add(listener),
    off: (_event, listener) => listeners.delete(listener),
  };
  return {
    room,
    setMetadata(value: string) {
      room.metadata = value;
      for (const listener of listeners) listener(value);
    },
    listeners,
  };
}

type StopCallRecording = (
  callId: string
) => Promise<Result<CallRecordingStopped, unknown>>;
type ResumeCallRecording = (
  callId: string
) => Promise<Result<CallRecordingResumed, unknown>>;
type DiscardCallRecording = (
  callId: string
) => Promise<Result<CallRecordingDiscarded, unknown>>;

function setup(
  onStopped: (callId: string) => void = () => {},
  stop = vi.fn<StopCallRecording>(async (callId) => ok({ ...STOPPED, callId })),
  resume = vi.fn<ResumeCallRecording>(async (callId) =>
    ok({ ...RESUMED, callId })
  ),
  onResumed: (callId: string, consentRequired: boolean) => void = () => {},
  onResumeFailed: () => void = () => {},
  discard = vi.fn<DiscardCallRecording>(async (callId) =>
    ok({ ...DISCARDED, callId })
  )
) {
  return createRoot((dispose) => {
    const [activeCallId, setActiveCallId] = createSignal<string | null>(null);
    const [room, setRoom] = createSignal<RecordingRoom | null>(null);
    const recording = createCallRecording({
      connect: async (joined) => {
        setActiveCallId(joined.callId);
      },
      activeCallId,
      room,
      stopCallRecording: stop,
      resumeCallRecording: resume,
      discardCallRecording: discard,
      onStopped,
      onResumed,
      onResumeFailed,
    });
    return {
      recording,
      stop,
      resume,
      discard,
      setActiveCallId,
      setRoom,
      dispose,
    };
  });
}

describe('createCallRecording', () => {
  it('reads whether the joined call is recorded, and who may stop it', async () => {
    const owner = setup();
    expect(owner.recording.status()).toBe('off');
    await owner.recording.connectWithToken(token(true, true));
    expect(owner.recording.status()).toBe('recording');
    expect(owner.recording.canStop()).toBe(true);

    const participant = setup();
    await participant.recording.connectWithToken(token(true, false));
    expect(participant.recording.status()).toBe('recording');
    expect(participant.recording.canStop()).toBe(false);

    const unrecorded = setup();
    await unrecorded.recording.connectWithToken(token(false, false));
    expect(unrecorded.recording.status()).toBe('off');
    for (const each of [owner, participant, unrecorded]) each.dispose();
  });

  it('stops the recording for its owner', async () => {
    const { recording, stop, dispose } = setup();
    await recording.connectWithToken(token(true, true));

    expect(await recording.stop()).toBe(true);

    expect(stop).toHaveBeenCalledWith('call-1');
    expect(recording.status()).toBe('stopped');
    expect(recording.canStop()).toBe(false);
    // Asking again reports it stopped without asking the server.
    expect(await recording.stop()).toBe(true);
    expect(stop).toHaveBeenCalledTimes(1);
    dispose();
  });

  it('keeps recording when the stop fails', async () => {
    const { recording, dispose } = setup(
      undefined,
      vi.fn<StopCallRecording>(async () =>
        err([{ code: 'UNKNOWN', message: 'down' }])
      )
    );
    await recording.connectWithToken(token(true, true));

    expect(await recording.stop()).toBe(false);

    expect(recording.status()).toBe('recording');
    expect(recording.canStop()).toBe(true);
    dispose();
  });

  it('never asks the server for someone who may not stop it', async () => {
    const { recording, stop, dispose } = setup();
    await recording.connectWithToken(token(true, false));

    expect(await recording.stop()).toBe(false);

    expect(stop).not.toHaveBeenCalled();
    dispose();
  });

  it('hears a stop made elsewhere, for this call only', async () => {
    const onStopped = vi.fn();
    const { recording, dispose } = setup(onStopped);
    await recording.connectWithToken(token(true, false));

    recording.markStopped('another-call');
    expect(recording.status()).toBe('recording');
    recording.markStopped('call-1');
    expect(recording.status()).toBe('stopped');
    recording.markStopped('call-1');
    expect(onStopped).toHaveBeenCalledExactlyOnceWith('call-1');
    dispose();
  });

  it('hears the stop from the room, including when it joined after it', async () => {
    const { recording, setRoom, dispose } = setup();
    await recording.connectWithToken(token(true, false));
    const live = fakeRoom();
    setRoom(live.room);
    expect(recording.status()).toBe('recording');

    live.setMetadata('{"recordingStopped":true}');
    expect(recording.status()).toBe('stopped');

    // A room that already says so, read as it connects.
    const later = setup();
    await later.recording.connectWithToken(token(true, false));
    later.setRoom(fakeRoom('{"recordingStopped":true}').room);
    expect(later.recording.status()).toBe('stopped');

    setRoom(null);
    expect(live.listeners.size).toBe(0);
    later.dispose();
    dispose();
  });

  it('shows the owner their stop at once, pending until the server answers', async () => {
    const onStopped = vi.fn();
    let answer: (result: Result<CallRecordingStopped, unknown>) => void =
      () => {};
    const { recording, dispose } = setup(
      onStopped,
      vi.fn<StopCallRecording>(
        () =>
          new Promise((resolve) => {
            answer = resolve;
          })
      )
    );
    await recording.connectWithToken(token(true, true));

    const stopping = recording.stop();

    expect(recording.status()).toBe('stopped');
    expect(recording.pending()).toBe('stop');
    // Nothing more to ask while it waits.
    expect(recording.canStop()).toBe(false);
    expect(recording.canResume()).toBe(false);
    expect(onStopped).not.toHaveBeenCalled();

    answer(ok(STOPPED));
    expect(await stopping).toBe(true);
    expect(recording.status()).toBe('stopped');
    expect(recording.pending()).toBeNull();
    expect(recording.canResume()).toBe(true);
    expect(onStopped).toHaveBeenCalledExactlyOnceWith('call-1');
    dispose();
  });

  it('takes back a stop the server refuses', async () => {
    let answer: (result: Result<CallRecordingStopped, unknown>) => void =
      () => {};
    const { recording, dispose } = setup(
      undefined,
      vi.fn<StopCallRecording>(
        () =>
          new Promise((resolve) => {
            answer = resolve;
          })
      )
    );
    await recording.connectWithToken(token(true, true));

    const stopping = recording.stop();
    expect(recording.status()).toBe('stopped');

    answer(err([{ code: 'UNKNOWN', message: 'down' }]));
    expect(await stopping).toBe(false);
    expect(recording.status()).toBe('recording');
    expect(recording.pending()).toBeNull();
    expect(recording.canStop()).toBe(true);
    dispose();
  });

  it('stops waiting once the room says the stop happened', async () => {
    const onStopped = vi.fn();
    let answer: (result: Result<CallRecordingStopped, unknown>) => void =
      () => {};
    const { recording, setRoom, dispose } = setup(
      onStopped,
      vi.fn<StopCallRecording>(
        () =>
          new Promise((resolve) => {
            answer = resolve;
          })
      )
    );
    await recording.connectWithToken(token(true, true));
    const live = fakeRoom();
    setRoom(live.room);

    const stopping = recording.stop();
    // The server announces the stop before it answers.
    live.setMetadata('{"recordingStopped":true,"resumeFailed":false}');
    expect(recording.pending()).toBeNull();
    expect(onStopped).toHaveBeenCalledOnce();

    answer(ok(STOPPED));
    expect(await stopping).toBe(true);
    expect(recording.status()).toBe('stopped');
    expect(onStopped).toHaveBeenCalledOnce();
    dispose();
  });

  it('forgets a call once another one is active', async () => {
    const { recording, setActiveCallId, dispose } = setup();
    await recording.connectWithToken(token(true, true));
    setActiveCallId('call-2');
    expect(recording.status()).toBe('off');
    expect(recording.canStop()).toBe(false);
    dispose();
  });
});

describe('resuming a stopped recording', () => {
  it('lets only the owner resume, and records again once it has', async () => {
    const onResumed = vi.fn();
    const owner = setup(undefined, undefined, undefined, onResumed);
    await owner.recording.connectWithToken(stoppedToken(true));
    expect(owner.recording.status()).toBe('stopped');
    expect(owner.recording.canResume()).toBe(true);
    expect(owner.recording.canStop()).toBe(false);

    expect(await owner.recording.resume()).toBe(true);

    expect(owner.resume).toHaveBeenCalledWith('call-1');
    expect(owner.recording.status()).toBe('recording');
    expect(owner.recording.canStop()).toBe(true);
    expect(owner.recording.canResume()).toBe(false);
    // The owner set the consent policy; they are never asked.
    expect(onResumed).toHaveBeenCalledExactlyOnceWith('call-1', false);
    // Asking again answers that it records, without the server.
    expect(await owner.recording.resume()).toBe(true);
    expect(owner.resume).toHaveBeenCalledTimes(1);

    const participant = setup();
    await participant.recording.connectWithToken(stoppedToken(false));
    expect(participant.recording.status()).toBe('stopped');
    expect(participant.recording.canResume()).toBe(false);
    expect(await participant.recording.resume()).toBe(false);
    expect(participant.resume).not.toHaveBeenCalled();
    owner.dispose();
    participant.dispose();
  });

  it('stays stopped when the resume fails', async () => {
    const { recording, dispose } = setup(
      undefined,
      undefined,
      vi.fn<ResumeCallRecording>(async () =>
        err([{ code: 'UNKNOWN', message: 'down' }])
      )
    );
    await recording.connectWithToken(stoppedToken(true));

    expect(await recording.resume()).toBe(false);

    expect(recording.status()).toBe('stopped');
    expect(recording.canResume()).toBe(true);
    dispose();
  });

  it('stops and resumes again and again', async () => {
    const onStopped = vi.fn();
    const onResumed = vi.fn();
    const { recording, dispose } = setup(
      onStopped,
      undefined,
      undefined,
      onResumed
    );
    await recording.connectWithToken(token(true, true));
    for (let round = 0; round < 3; round += 1) {
      expect(await recording.stop()).toBe(true);
      expect(recording.status()).toBe('stopped');
      expect(await recording.resume()).toBe(true);
      expect(recording.status()).toBe('recording');
    }
    expect(onStopped).toHaveBeenCalledTimes(3);
    expect(onResumed).toHaveBeenCalledTimes(3);
    dispose();
  });

  it('hears a resume from the room, and whether to ask consent again', async () => {
    const onResumed = vi.fn();
    const { recording, setRoom, dispose } = setup(
      undefined,
      undefined,
      undefined,
      onResumed
    );
    await recording.connectWithToken(token(true, false));
    const live = fakeRoom();
    setRoom(live.room);

    live.setMetadata('{"recordingStopped":true}');
    expect(recording.status()).toBe('stopped');
    live.setMetadata('{"recordingStopped":false,"consentRequired":true}');
    expect(recording.status()).toBe('recording');
    expect(onResumed).toHaveBeenCalledExactlyOnceWith('call-1', true);

    // Joined after the resume: the join already says it records.
    const later = setup(undefined, undefined, undefined, onResumed);
    await later.recording.connectWithToken(token(true, false));
    later.setRoom(
      fakeRoom('{"recordingStopped":false,"consentRequired":true}').room
    );
    expect(later.recording.status()).toBe('recording');
    expect(onResumed).toHaveBeenCalledOnce();
    later.dispose();
    dispose();
  });

  it('ends stopped when a resume the room never heard of is undone', async () => {
    const onResumeFailed = vi.fn();
    const live = fakeRoom('{"recordingStopped":true}');
    const { recording, setRoom, dispose } = setup(
      undefined,
      undefined,
      vi.fn<ResumeCallRecording>(async () => {
        // The room didn't take the resume, so the server announces the
        // stop that undoes it before answering.
        live.setMetadata('{"recordingStopped":true,"resumeFailed":true}');
        return err([{ code: 'INTERNAL_SERVER_ERROR', message: 'room' }]);
      }),
      undefined,
      onResumeFailed
    );
    await recording.connectWithToken(stoppedToken(true));
    setRoom(live.room);

    expect(await recording.resume()).toBe(false);

    expect(recording.status()).toBe('stopped');
    expect(recording.pending()).toBeNull();
    expect(recording.canResume()).toBe(true);
    // The failed request reports it; the room doesn't say it again.
    expect(onResumeFailed).not.toHaveBeenCalled();
    dispose();
  });

  it('shows the owner their resume at once, and tells them when the server takes it back', async () => {
    const onResumeFailed = vi.fn();
    let answer: (result: Result<CallRecordingResumed, unknown>) => void =
      () => {};
    const live = fakeRoom('{"recordingStopped":true}');
    const { recording, setRoom, dispose } = setup(
      undefined,
      undefined,
      vi.fn<ResumeCallRecording>(
        () =>
          new Promise((resolve) => {
            answer = resolve;
          })
      ),
      undefined,
      onResumeFailed
    );
    await recording.connectWithToken(stoppedToken(true));
    setRoom(live.room);

    const resuming = recording.resume();
    expect(recording.status()).toBe('recording');
    expect(recording.pending()).toBe('resume');
    expect(recording.canStop()).toBe(false);

    answer(ok(RESUMED));
    expect(await resuming).toBe(true);
    expect(recording.pending()).toBeNull();
    expect(recording.canStop()).toBe(true);

    // The recorder won't start after the server answered: it stops the
    // recording again and says why.
    live.setMetadata('{"recordingStopped":true,"resumeFailed":true}');
    expect(recording.status()).toBe('stopped');
    expect(recording.canResume()).toBe(true);
    expect(onResumeFailed).toHaveBeenCalledOnce();
    dispose();
  });

  it('tells only the owner that a resume failed', async () => {
    const onResumeFailed = vi.fn();
    const { recording, setRoom, dispose } = setup(
      undefined,
      undefined,
      undefined,
      undefined,
      onResumeFailed
    );
    await recording.connectWithToken(token(true, false));
    const live = fakeRoom();
    setRoom(live.room);

    live.setMetadata('{"recordingStopped":true,"resumeFailed":true}');

    expect(recording.status()).toBe('stopped');
    expect(onResumeFailed).not.toHaveBeenCalled();
    dispose();
  });

  it('hears a stop or resume made while it was joining', async () => {
    const onResumed = vi.fn();
    const { recording, setRoom, dispose } = setup(
      undefined,
      undefined,
      undefined,
      onResumed
    );
    // The room is up before the join answer is kept: it resumed meanwhile.
    setRoom(fakeRoom('{"recordingStopped":false,"consentRequired":true}').room);
    await recording.connectWithToken(stoppedToken(false));

    expect(recording.status()).toBe('recording');
    expect(onResumed).toHaveBeenCalledExactlyOnceWith('call-1', true);
    dispose();
  });

  it('hears a resume from the participant event, for this call only', async () => {
    const onResumed = vi.fn();
    const { recording, dispose } = setup(
      undefined,
      undefined,
      undefined,
      onResumed
    );
    await recording.connectWithToken(stoppedToken(false));

    recording.markResumed('another-call', true);
    expect(recording.status()).toBe('stopped');
    recording.markResumed('call-1', true);
    recording.markResumed('call-1', true);
    expect(recording.status()).toBe('recording');
    expect(onResumed).toHaveBeenCalledExactlyOnceWith('call-1', true);
    dispose();
  });
});

describe('stopping and deleting the recording', () => {
  it('lets the owner delete it while recording, which stops it, then start it again', async () => {
    const onStopped = vi.fn();
    const onResumed = vi.fn();
    const { recording, discard, resume, dispose } = setup(
      onStopped,
      undefined,
      undefined,
      onResumed
    );
    await recording.connectWithToken(token(true, true));
    expect(recording.canDiscard()).toBe(true);

    expect(await recording.discard()).toBe(true);

    expect(discard).toHaveBeenCalledExactlyOnceWith('call-1');
    expect(recording.status()).toBe('discarded');
    // Nothing records now, so whoever was asked to agree is asked no more.
    expect(onStopped).toHaveBeenCalledExactlyOnceWith('call-1');
    expect(recording.canDiscard()).toBe(false);
    expect(recording.canStop()).toBe(false);
    expect(recording.canResume()).toBe(true);
    // Asking again answers that it is deleted, without the server.
    expect(await recording.discard()).toBe(true);
    expect(discard).toHaveBeenCalledTimes(1);

    expect(await recording.resume()).toBe(true);
    expect(resume).toHaveBeenCalledExactlyOnceWith('call-1');
    expect(recording.status()).toBe('recording');
    expect(onResumed).toHaveBeenCalledExactlyOnceWith('call-1', false);
    dispose();
  });

  it('shows the delete at once, waits on it, and takes back one refused', async () => {
    let answer: (result: Result<CallRecordingDiscarded, unknown>) => void =
      () => {};
    const waitForAnswer = vi.fn<DiscardCallRecording>(
      () =>
        new Promise((resolve) => {
          answer = resolve;
        })
    );
    const onStopped = vi.fn();
    const { recording, setRoom, dispose } = setup(
      onStopped,
      undefined,
      undefined,
      undefined,
      undefined,
      waitForAnswer
    );
    await recording.connectWithToken(token(true, true));
    const live = fakeRoom();
    setRoom(live.room);

    const refused = recording.discard();
    expect(recording.status()).toBe('discarded');
    expect(recording.pending()).toBe('discard');
    expect(recording.canDiscard()).toBe(false);
    expect(recording.canResume()).toBe(false);
    answer(err([{ code: 'UNKNOWN', message: 'down' }]));
    expect(await refused).toBe(false);
    expect(recording.status()).toBe('recording');
    expect(recording.pending()).toBeNull();
    expect(onStopped).not.toHaveBeenCalled();

    const deleting = recording.discard();
    // A server that still says the stop first leaves the delete showing.
    live.setMetadata('{"recordingStopped":true}');
    expect(recording.status()).toBe('discarded');
    expect(recording.pending()).toBe('discard');
    live.setMetadata('{"recordingStopped":true,"recordingDiscarded":true}');
    expect(recording.pending()).toBeNull();
    expect(onStopped).toHaveBeenCalledExactlyOnceWith('call-1');
    answer(ok(DISCARDED));
    expect(await deleting).toBe(true);
    expect(recording.status()).toBe('discarded');
    expect(onStopped).toHaveBeenCalledTimes(1);
    dispose();
  });

  it('hears a delete from elsewhere while its own stop or resume waits', async () => {
    let answerStop: (result: Result<CallRecordingStopped, unknown>) => void =
      () => {};
    const onStopped = vi.fn();
    const { recording, setRoom, dispose } = setup(
      onStopped,
      vi.fn<StopCallRecording>(
        () =>
          new Promise((resolve) => {
            answerStop = resolve;
          })
      )
    );
    await recording.connectWithToken(token(true, true));
    const live = fakeRoom();
    setRoom(live.room);

    const stopping = recording.stop();
    // The owner's other device deletes it before this stop is answered.
    live.setMetadata('{"recordingStopped":true,"recordingDiscarded":true}');
    expect(recording.status()).toBe('discarded');
    // It was still recording: the delete stopped it.
    expect(onStopped).toHaveBeenCalledExactlyOnceWith('call-1');
    answerStop(ok(STOPPED));
    // Stopped is what the owner asked for, so no failure to report.
    expect(await stopping).toBe(true);
    dispose();
  });

  it('deletes a paused recording without hearing a second stop', async () => {
    const onStopped = vi.fn();
    const { recording, dispose } = setup(onStopped);
    await recording.connectWithToken(stoppedToken(true));
    expect(recording.canDiscard()).toBe(true);
    expect(await recording.discard()).toBe(true);
    expect(recording.status()).toBe('discarded');
    expect(onStopped).not.toHaveBeenCalled();
    dispose();
  });

  it('keeps the recording when the delete fails', async () => {
    const { recording, dispose } = setup(
      undefined,
      undefined,
      undefined,
      undefined,
      undefined,
      vi.fn<DiscardCallRecording>(async () => err(new Error('down')))
    );
    await recording.connectWithToken(token(true, true));
    expect(await recording.discard()).toBe(false);
    expect(recording.status()).toBe('recording');
    expect(recording.canDiscard()).toBe(true);
    dispose();
  });

  it('never asks the server for someone who may not delete it', async () => {
    const { recording, discard, dispose } = setup();
    await recording.connectWithToken(token(true, false));
    expect(recording.canDiscard()).toBe(false);
    expect(await recording.discard()).toBe(false);
    expect(discard).not.toHaveBeenCalled();
    expect(recording.status()).toBe('recording');
    dispose();
  });

  it('hears a delete from the room and the participant event, for this call only', async () => {
    const onStopped = vi.fn();
    const { recording, setRoom, dispose } = setup(onStopped);
    const fake = fakeRoom();
    setRoom(fake.room);
    await recording.connectWithToken(token(true, false));
    recording.markDiscarded('call-2');
    expect(recording.status()).toBe('recording');

    fake.setMetadata('{"recordingStopped":true,"recordingDiscarded":true}');
    expect(recording.status()).toBe('discarded');
    expect(onStopped).toHaveBeenCalledExactlyOnceWith('call-1');
    // The event that follows changes nothing more.
    recording.markDiscarded('call-1');
    expect(onStopped).toHaveBeenCalledTimes(1);

    fake.setMetadata('{"recordingStopped":false,"consentRequired":true}');
    expect(recording.status()).toBe('recording');
    dispose();
  });

  it('hears the stop a delete starts with, then the delete, as one stop', async () => {
    const onStopped = vi.fn();
    const { recording, setRoom, dispose } = setup(onStopped);
    const fake = fakeRoom();
    setRoom(fake.room);
    await recording.connectWithToken(token(true, false));
    // The server runs the stop's steps first and says so, then deletes.
    fake.setMetadata('{"recordingStopped":true}');
    expect(recording.status()).toBe('stopped');
    fake.setMetadata('{"recordingStopped":true,"recordingDiscarded":true}');
    expect(recording.status()).toBe('discarded');
    expect(onStopped).toHaveBeenCalledExactlyOnceWith('call-1');
    dispose();
  });

  it('joins a call whose recording was deleted as not recording', async () => {
    const owner = setup();
    await owner.recording.connectWithToken({
      ...stoppedToken(true),
      recordingDiscarded: true,
    });
    expect(owner.recording.status()).toBe('discarded');
    expect(owner.recording.canResume()).toBe(true);
    expect(owner.recording.canDiscard()).toBe(false);
    owner.dispose();
  });
});

describe('roomRecording', () => {
  it('reads the stop and the resume the server writes', () => {
    expect(roomRecording('{"recordingStopped":true}')).toEqual({
      kind: 'stopped',
      resumeFailed: false,
    });
    expect(
      roomRecording('{"recordingStopped":true,"resumeFailed":true}')
    ).toEqual({ kind: 'stopped', resumeFailed: true });
    expect(
      roomRecording('{"recordingStopped":true,"recordingDiscarded":true}')
    ).toEqual({ kind: 'discarded' });
    expect(
      roomRecording('{"recordingStopped":false,"consentRequired":false}')
    ).toEqual({ kind: 'resumed', consentRequired: false });
    // A resume that doesn't say asks again.
    expect(roomRecording('{"recordingStopped":false}')).toEqual({
      kind: 'resumed',
      consentRequired: true,
    });
    expect(roomRecording('{"recordingStopped":"no"}')).toBeNull();
    expect(roomRecording('{}')).toBeNull();
    expect(roomRecording(undefined)).toBeNull();
  });
});

describe('roomSaysRecordingStopped', () => {
  it('reads only the stop the server writes', () => {
    expect(roomSaysRecordingStopped('{"recordingStopped":true}')).toBe(true);
    expect(
      roomSaysRecordingStopped(
        '{"recordingStopped":true,"recordingDiscarded":true}'
      )
    ).toBe(true);
    expect(roomSaysRecordingStopped('{"recordingStopped":"yes"}')).toBe(false);
    expect(roomSaysRecordingStopped('not json')).toBe(false);
    expect(roomSaysRecordingStopped('')).toBe(false);
    expect(roomSaysRecordingStopped(undefined)).toBe(false);
  });
});

describe('createRecordingChangeConfirm', () => {
  function confirmSetup(changed: boolean, allowed = true) {
    return createRoot((dispose) => {
      let finish: (value: boolean) => void = () => {};
      const onFailed = vi.fn();
      const change = vi.fn(
        () =>
          new Promise<boolean>((resolve) => {
            finish = resolve;
          })
      );
      const confirm = createRecordingChangeConfirm({
        allowed: () => allowed,
        change,
        onFailed,
      });
      return {
        confirm,
        change,
        onFailed,
        finish: () => finish(changed),
        dispose,
      };
    });
  }

  it('opens only for someone who may make the change', () => {
    const { confirm, dispose } = confirmSetup(true, false);
    confirm.request();
    expect(confirm.open()).toBe(false);
    dispose();
  });

  it('closes as soon as the owner confirms, while the change runs', async () => {
    const { confirm, change, onFailed, finish, dispose } = confirmSetup(true);
    confirm.request();
    expect(confirm.open()).toBe(true);

    const running = confirm.confirm();

    expect(confirm.open()).toBe(false);
    expect(change).toHaveBeenCalledOnce();
    finish();
    await running;
    expect(onFailed).not.toHaveBeenCalled();
    dispose();
  });

  it('reports a change that failed', async () => {
    const { confirm, onFailed, finish, dispose } = confirmSetup(false);
    confirm.request();
    const running = confirm.confirm();
    finish();
    await running;
    expect(onFailed).toHaveBeenCalledOnce();
    expect(confirm.open()).toBe(false);
    dispose();
  });
});

describe('createRecordingConsent once the recording stopped', () => {
  it('asks nobody to agree and closes a notice still open', () => {
    createRoot((dispose) => {
      const consent = createRecordingConsent();
      consent.connecting({
        callId: 'call-1',
        recordingEnabled: true,
        consentRequired: true,
      });
      consent.joined('call-1', { microphone: true, camera: false });
      expect(consent.hasConsent('call-1')).toBe(false);
      expect(consent.noticeOpen('call-1')).toBe(true);

      consent.stopped('call-1');

      expect(consent.hasConsent('call-1')).toBe(true);
      expect(consent.recorded('call-1')).toBe(false);
      expect(consent.noticeOpen('call-1')).toBe(false);
      dispose();
    });
  });
});

describe('createRecordingConsent once the recording resumed', () => {
  function joinedAskingConsent() {
    const consent = createRecordingConsent();
    consent.connecting({
      callId: 'call-1',
      recordingEnabled: true,
      consentRequired: true,
    });
    return consent;
  }

  it('asks someone who never agreed again, before anything is published', () => {
    createRoot((dispose) => {
      const consent = joinedAskingConsent();
      consent.joined('call-1', { microphone: true, camera: false });
      consent.stopped('call-1');
      expect(consent.hasConsent('call-1')).toBe(true);

      const takeDown = consent.resumed('call-1', true, {
        microphone: true,
        camera: true,
      });

      expect(takeDown).toBe(true);
      expect(consent.hasConsent('call-1')).toBe(false);
      expect(consent.recorded('call-1')).toBe(true);
      expect(consent.noticeOpen('call-1')).toBe(true);
      // Agreeing turns back on what they had on when it resumed.
      expect(consent.consent('call-1')).toEqual({
        microphone: true,
        camera: true,
      });
      expect(consent.hasConsent('call-1')).toBe(true);
      dispose();
    });
  });

  it('does not ask someone who agreed earlier in the call', () => {
    createRoot((dispose) => {
      const consent = joinedAskingConsent();
      consent.joined('call-1', { microphone: true, camera: false });
      consent.consent('call-1');
      consent.stopped('call-1');

      expect(
        consent.resumed('call-1', true, { microphone: true, camera: false })
      ).toBe(false);
      expect(consent.hasConsent('call-1')).toBe(true);
      expect(consent.noticeOpen('call-1')).toBe(false);
      dispose();
    });
  });

  it('asks someone who joined while it was stopped, and nobody when the owner does not ask', () => {
    createRoot((dispose) => {
      const consent = createRecordingConsent();
      // Joined while stopped: the join asked nothing.
      consent.connecting({
        callId: 'call-1',
        recordingEnabled: false,
        consentRequired: false,
      });
      expect(consent.hasConsent('call-1')).toBe(true);
      expect(
        consent.resumed('call-1', true, { microphone: true, camera: false })
      ).toBe(true);
      expect(consent.hasConsent('call-1')).toBe(false);

      const unasked = createRecordingConsent();
      unasked.connecting({
        callId: 'call-2',
        recordingEnabled: false,
        consentRequired: false,
      });
      expect(
        unasked.resumed('call-2', false, { microphone: true, camera: false })
      ).toBe(false);
      expect(unasked.hasConsent('call-2')).toBe(true);
      expect(unasked.recorded('call-2')).toBe(true);
      dispose();
    });
  });
});
