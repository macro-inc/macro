import { Telemetry } from '@macro-inc/observability';
import type {
  CallRecordingStopped,
  CallTokenResponse,
} from '@service-call/client';
import type { RoomEvent } from 'livekit-client';
import type { Result } from 'neverthrow';
import {
  type Accessor,
  createEffect,
  createSignal,
  on,
  onCleanup,
} from 'solid-js';
import { createStore } from 'solid-js/store';
import type { CallSessionConnectMetadata } from '../CallSessionController';
import { LK_ROOM_EVENT } from '../livekit-loader';

type ConnectWithToken = (
  token: CallTokenResponse,
  metadata?: CallSessionConnectMetadata
) => Promise<void>;

/**
 * Whether the active call is recorded: `recording` while it is, `stopped`
 * once its owner stopped it partway, `off` when it never was (or there is no
 * call).
 */
export type CallRecordingStatus = 'off' | 'recording' | 'stopped';

type JoinedRecording = {
  callId: string;
  recording: boolean;
  canStop: boolean;
  stopped: boolean;
};

/** The part of the RTC room the recording follows: its metadata. */
export type RecordingRoom = {
  readonly metadata: string | undefined;
  on(
    event: RoomEvent.RoomMetadataChanged,
    listener: (metadata: string) => void
  ): unknown;
  off(
    event: RoomEvent.RoomMetadataChanged,
    listener: (metadata: string) => void
  ): unknown;
};

/** Room metadata the server sets when the owner stops the recording. */
export function roomSaysRecordingStopped(metadata: string | undefined) {
  if (!metadata) return false;
  try {
    const parsed: unknown = JSON.parse(metadata);
    return (
      typeof parsed === 'object' &&
      parsed !== null &&
      (parsed as { recordingStopped?: unknown }).recordingStopped === true
    );
  } catch {
    return false;
  }
}

/**
 * The active call's recording, as its join told this participant, kept
 * current when the owner stops it: by the stop itself on the owner's device,
 * by the RTC room's metadata for everyone in the room (guests included), and
 * by `markStopped` for the participant event.
 */
export function createCallRecording(options: {
  connect: ConnectWithToken;
  activeCallId: Accessor<string | null>;
  room: Accessor<RecordingRoom | null | undefined>;
  stopCallRecording: (
    callId: string
  ) => Promise<Result<CallRecordingStopped, unknown>>;
  /** Hears each call whose recording stopped, once. */
  onStopped?: (callId: string) => void;
}) {
  const [joined, setJoined] = createSignal<JoinedRecording | null>(null);

  const connectWithToken: ConnectWithToken = async (token, metadata) => {
    await options.connect(token, metadata);
    setJoined({
      callId: token.callId,
      recording: token.recordingEnabled,
      canStop: token.canStopRecording,
      stopped: false,
    });
  };

  const markStopped = (callId: string) => {
    const current = joined();
    if (!current || current.callId !== callId || !current.recording) return;
    setJoined({ ...current, recording: false, canStop: false, stopped: true });
    options.onStopped?.(callId);
  };

  createEffect(
    on(options.room, (active) => {
      if (!active) return;
      const read = () => {
        const callId = options.activeCallId();
        if (callId && options.room() === active) {
          if (roomSaysRecordingStopped(active.metadata)) markStopped(callId);
        }
      };
      read();
      active.on(LK_ROOM_EVENT.RoomMetadataChanged, read);
      onCleanup(() => active.off(LK_ROOM_EVENT.RoomMetadataChanged, read));
    })
  );

  const current = () => {
    const value = joined();
    return value && value.callId === options.activeCallId() ? value : null;
  };

  const status = (): CallRecordingStatus => {
    const value = current();
    if (!value) return 'off';
    if (value.recording) return 'recording';
    return value.stopped ? 'stopped' : 'off';
  };

  /**
   * Stop the active call's recording; only its owner may. Answers whether it
   * is stopped now, also when it already was.
   */
  const stop = async () => {
    const value = current();
    if (value?.stopped) return true;
    if (!value?.canStop) return false;
    const callId = value.callId;
    const result = await Telemetry.span('call.recording.stop', async (span) => {
      span.setAttr('call.id', callId);
      const response = await options.stopCallRecording(callId);
      span.setAttr('outcome', response.isOk() ? 'stopped' : 'failed');
      return response;
    });
    if (result.isErr()) return false;
    markStopped(callId);
    return true;
  };

  return {
    connectWithToken,
    status,
    canStop: () => status() === 'recording' && !!current()?.canStop,
    stop,
    markStopped,
  };
}

/**
 * The owner's confirm before stopping: opens only while they may stop, stays
 * open while the stop runs, and reports a stop that failed.
 */
export function createStopRecordingConfirm(options: {
  canStop: Accessor<boolean>;
  stop: () => Promise<boolean>;
  onFailed: () => void;
}) {
  const [state, setState] = createStore({ open: false, pending: false });
  const setOpen = (open: boolean) => {
    if (state.pending) return;
    setState('open', open && options.canStop());
  };
  const confirm = async () => {
    if (state.pending) return;
    setState('pending', true);
    const stopped = await options.stop();
    setState({ pending: false, open: false });
    if (!stopped) options.onFailed();
  };
  return {
    open: () => state.open,
    pending: () => state.pending,
    request: () => setOpen(true),
    setOpen,
    confirm,
  };
}
