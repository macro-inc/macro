import type {
  CallRecordingStopped,
  CallTokenResponse,
} from '@service-call/client';
import type { Room } from 'livekit-client';
import { err, ok, type Result } from 'neverthrow';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it, vi } from 'vitest';
import {
  createCallRecording,
  createStopRecordingConfirm,
  roomSaysRecordingStopped,
} from '../primitives/create-call-recording';
import { createRecordingConsent } from '../primitives/create-recording-consent';

const STOPPED = { callId: 'call-1', stoppedAt: '2026-07-27T18:03:00Z' };

const token = (
  recording: boolean,
  canStopRecording: boolean,
  callId = 'call-1'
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
});

/** A stand-in for the RTC room: its metadata and the listeners on it. */
function fakeRoom(metadata?: string) {
  const listeners = new Set<() => void>();
  const room = {
    metadata,
    on: (_event: string, listener: () => void) => listeners.add(listener),
    off: (_event: string, listener: () => void) => listeners.delete(listener),
  };
  return {
    room: room as unknown as Room,
    setMetadata(value: string) {
      room.metadata = value;
      for (const listener of listeners) listener();
    },
    listeners,
  };
}

type StopCallRecording = (
  callId: string
) => Promise<Result<CallRecordingStopped, unknown>>;

function setup(
  onStopped: (callId: string) => void = () => {},
  stop = vi.fn<StopCallRecording>(async (callId) => ok({ ...STOPPED, callId }))
) {
  return createRoot((dispose) => {
    const [activeCallId, setActiveCallId] = createSignal<string | null>(null);
    const [room, setRoom] = createSignal<Room | null>(null);
    const recording = createCallRecording({
      connect: async (joined) => {
        setActiveCallId(joined.callId);
      },
      activeCallId,
      room,
      stopCallRecording: stop,
      onStopped,
    });
    return { recording, stop, setActiveCallId, setRoom, dispose };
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

  it('forgets a call once another one is active', async () => {
    const { recording, setActiveCallId, dispose } = setup();
    await recording.connectWithToken(token(true, true));
    setActiveCallId('call-2');
    expect(recording.status()).toBe('off');
    expect(recording.canStop()).toBe(false);
    dispose();
  });
});

describe('roomSaysRecordingStopped', () => {
  it('reads only the stop the server writes', () => {
    expect(roomSaysRecordingStopped('{"recordingStopped":true}')).toBe(true);
    expect(roomSaysRecordingStopped('{"recordingStopped":"yes"}')).toBe(false);
    expect(roomSaysRecordingStopped('not json')).toBe(false);
    expect(roomSaysRecordingStopped('')).toBe(false);
    expect(roomSaysRecordingStopped(undefined)).toBe(false);
  });
});

describe('createStopRecordingConfirm', () => {
  function confirmSetup(stopped: boolean, canStop = true) {
    return createRoot((dispose) => {
      let finish: (value: boolean) => void = () => {};
      const onFailed = vi.fn();
      const confirm = createStopRecordingConfirm({
        canStop: () => canStop,
        stop: () =>
          new Promise<boolean>((resolve) => {
            finish = resolve;
          }),
        onFailed,
      });
      return {
        confirm,
        onFailed,
        finish: () => finish(stopped),
        dispose,
      };
    });
  }

  it('opens only for someone who may stop it', () => {
    const { confirm, dispose } = confirmSetup(true, false);
    confirm.request();
    expect(confirm.open()).toBe(false);
    dispose();
  });

  it('stays open while the stop runs, then closes', async () => {
    const { confirm, onFailed, finish, dispose } = confirmSetup(true);
    confirm.request();
    const running = confirm.confirm();
    expect(confirm.pending()).toBe(true);
    confirm.setOpen(false);
    expect(confirm.open()).toBe(true);

    finish();
    await running;

    expect(confirm.open()).toBe(false);
    expect(confirm.pending()).toBe(false);
    expect(onFailed).not.toHaveBeenCalled();
    dispose();
  });

  it('reports a stop that failed', async () => {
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
