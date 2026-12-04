import { beginInteraction } from '@app/observability/flow';
import { Telemetry } from '@macro-inc/observability';
import type {
  CallRecordingDiscarded,
  CallRecordingResumed,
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
 * while its owner has stopped it (they may resume it), `discarded` while it is
 * stopped after its owner deleted everything it had recorded (they may start
 * it again), `off` when it never was (or there is no call).
 */
export type CallRecordingStatus = 'off' | 'recording' | 'stopped' | 'discarded';

/** Nothing is recorded now, and the owner may record again. */
function isHeld(status: CallRecordingStatus) {
  return status === 'stopped' || status === 'discarded';
}

type JoinedRecording = {
  callId: string;
  status: CallRecordingStatus;
  /** This participant owns the call, so they stop, resume and delete it. */
  owner: boolean;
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

/**
 * What the room's metadata says about its recording, as the server writes it
 * when the owner stops (`{"recordingStopped":true}`), stops and deletes
 * (`{"recordingStopped":true,"recordingDiscarded":true}`) or resumes it
 * (`{"recordingStopped":false,"consentRequired":…}`); `null` for a room
 * whose recording was never stopped, or metadata that isn't the server's.
 */
export type RoomRecording =
  | { kind: 'stopped' }
  | { kind: 'discarded' }
  | { kind: 'resumed'; consentRequired: boolean };

export function roomRecording(
  metadata: string | undefined
): RoomRecording | null {
  if (!metadata) return null;
  let parsed: unknown;
  try {
    parsed = JSON.parse(metadata);
  } catch {
    return null;
  }
  if (typeof parsed !== 'object' || parsed === null) return null;
  const { recordingStopped, recordingDiscarded, consentRequired } = parsed as {
    recordingStopped?: unknown;
    recordingDiscarded?: unknown;
    consentRequired?: unknown;
  };
  if (recordingStopped === true)
    return { kind: recordingDiscarded === true ? 'discarded' : 'stopped' };
  if (recordingStopped !== false) return null;
  // Asking again is the safe reading of a resume that doesn't say.
  return { kind: 'resumed', consentRequired: consentRequired !== false };
}

/** Room metadata the server sets when the owner stops the recording. */
export function roomSaysRecordingStopped(metadata: string | undefined) {
  const kind = roomRecording(metadata)?.kind;
  return kind === 'stopped' || kind === 'discarded';
}

function joinedStatus(token: CallTokenResponse): CallRecordingStatus {
  if (token.recordingEnabled) return 'recording';
  if (!token.recordingStopped) return 'off';
  return token.recordingDiscarded ? 'discarded' : 'stopped';
}

/**
 * The active call's recording, as its join told this participant, kept
 * current when the owner stops, resumes or deletes it: by the change itself
 * on the owner's device, by the RTC room's metadata for everyone in the room
 * (guests included), and by `markStopped` / `markResumed` / `markDiscarded`
 * for the participant events.
 */
export function createCallRecording(options: {
  connect: ConnectWithToken;
  activeCallId: Accessor<string | null>;
  room: Accessor<RecordingRoom | null | undefined>;
  stopCallRecording: (
    callId: string
  ) => Promise<Result<CallRecordingStopped, unknown>>;
  resumeCallRecording: (
    callId: string
  ) => Promise<Result<CallRecordingResumed, unknown>>;
  discardCallRecording: (
    callId: string
  ) => Promise<Result<CallRecordingDiscarded, unknown>>;
  /**
   * Hears each call whose recording stopped, once per stop, also when the
   * stop deleted what was recorded.
   */
  onStopped?: (callId: string) => void;
  /**
   * Hears each call whose recording resumed, once per resume, and whether
   * this participant must agree again before anything of theirs is
   * published (never for the owner).
   */
  onResumed?: (callId: string, consentRequired: boolean) => void;
}) {
  const [joined, setJoined] = createSignal<JoinedRecording | null>(null);

  const markStopped = (callId: string) => {
    const current = joined();
    if (!current || current.callId !== callId) return;
    if (current.status !== 'recording') return;
    setJoined({ ...current, status: 'stopped' });
    options.onStopped?.(callId);
  };

  /**
   * The owner stopped the recording and deleted what it had recorded, from
   * recording or from paused. Nothing is recorded now, as after a stop.
   */
  const markDiscarded = (callId: string) => {
    const current = joined();
    if (!current || current.callId !== callId) return;
    if (current.status !== 'recording' && current.status !== 'stopped') return;
    setJoined({ ...current, status: 'discarded' });
    if (current.status === 'recording') options.onStopped?.(callId);
  };

  const markResumed = (callId: string, consentRequired: boolean) => {
    const current = joined();
    if (!current || current.callId !== callId) return;
    if (!isHeld(current.status)) return;
    setJoined({ ...current, status: 'recording' });
    options.onResumed?.(callId, consentRequired && !current.owner);
  };

  /** Follow what the active room's metadata says about the recording. */
  const readRoom = () => {
    const room = options.room();
    const callId = options.activeCallId();
    if (!room || !callId) return;
    const said = roomRecording(room.metadata);
    if (said?.kind === 'stopped') markStopped(callId);
    if (said?.kind === 'discarded') markDiscarded(callId);
    if (said?.kind === 'resumed') markResumed(callId, said.consentRequired);
  };

  createEffect(
    on(options.room, (active) => {
      if (!active) return;
      const read = () => {
        if (options.room() === active) readRoom();
      };
      read();
      active.on(LK_ROOM_EVENT.RoomMetadataChanged, read);
      onCleanup(() => active.off(LK_ROOM_EVENT.RoomMetadataChanged, read));
    })
  );

  const connectWithToken: ConnectWithToken = async (token, metadata) => {
    await options.connect(token, metadata);
    setJoined({
      callId: token.callId,
      status: joinedStatus(token),
      owner: token.canStopRecording || token.canResumeRecording,
    });
    // A stop, resume or delete between the token and the connect changed the
    // room's metadata before anything here listened for the call.
    readRoom();
  };

  const current = () => {
    const value = joined();
    return value && value.callId === options.activeCallId() ? value : null;
  };

  const status = (): CallRecordingStatus => current()?.status ?? 'off';
  const owner = () => current()?.owner === true;

  /**
   * Stop the active call's recording; only its owner may. Answers whether it
   * is stopped now, also when it already was.
   */
  const stop = async () => {
    const value = current();
    if (value?.status === 'stopped') return true;
    if (value?.status !== 'recording' || !value.owner) return false;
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

  /**
   * Resume the active call's stopped recording; only its owner may. Answers
   * whether it records now, also when it already did. A resume that fails
   * changes nothing here: the server announced it before starting the
   * recorder and announces the stop that undoes it, so the room's metadata
   * and the participant events decide what the pill says.
   */
  const resume = async () => {
    const value = current();
    if (value?.status === 'recording') return true;
    if (!value || !isHeld(value.status) || !value.owner) return false;
    const callId = value.callId;
    const result = await Telemetry.span(
      'call.recording.resume',
      async (span) => {
        span.setAttr('call.id', callId);
        const response = await options.resumeCallRecording(callId);
        span.setAttr('outcome', response.isOk() ? 'resumed' : 'failed');
        return response;
      }
    );
    if (result.isErr()) return false;
    markResumed(callId, false);
    return true;
  };

  /**
   * Stop the active call's recording and delete everything it recorded,
   * transcript included, for everyone; only its owner may, while it records
   * or is paused. Answers whether it is deleted now, also when it already was.
   */
  const discard = async () => {
    const value = current();
    if (value?.status === 'discarded') return true;
    if (!value || !value.owner) return false;
    if (value.status !== 'recording' && value.status !== 'stopped')
      return false;
    const callId = value.callId;
    const result = await Telemetry.span(
      'call.recording.discard',
      async (span) => {
        span.setAttr('call.id', callId);
        span.setAttr('call.recording.from', value.status);
        const response = await options.discardCallRecording(callId);
        span.setAttr('outcome', response.isOk() ? 'discarded' : 'failed');
        return response;
      }
    );
    if (result.isErr()) return false;
    markDiscarded(callId);
    return true;
  };

  return {
    connectWithToken,
    status,
    canStop: () => status() === 'recording' && owner(),
    canResume: () => isHeld(status()) && owner(),
    canDiscard: () =>
      (status() === 'recording' || status() === 'stopped') && owner(),
    stop,
    resume,
    discard,
    markStopped,
    markResumed,
    markDiscarded,
  };
}

/**
 * The owner's confirm before a change to the recording (resuming or starting
 * it, or stopping and deleting it): opens only while they may make the
 * change, stays open while it runs, and reports a change that failed.
 */
export function createRecordingChangeConfirm(options: {
  allowed: Accessor<boolean>;
  change: () => Promise<boolean>;
  onFailed: () => void;
}) {
  const [state, setState] = createStore({ open: false, pending: false });
  const setOpen = (open: boolean) => {
    if (state.pending) return;
    setState('open', open && options.allowed());
  };
  const confirm = async () => {
    if (state.pending) return;
    setState('pending', true);
    const changed = await options.change();
    setState({ pending: false, open: false });
    if (!changed) options.onFailed();
  };
  return {
    open: () => state.open,
    pending: () => state.pending,
    request: () => setOpen(true),
    setOpen,
    confirm,
  };
}

/**
 * The owner's Stop and delete recording: asks first, as it can't be undone,
 * then deletes as the interaction their confirm started, so its request joins
 * that trace.
 */
export function createRecordingDiscardConfirm(options: {
  recording: {
    canDiscard: Accessor<boolean>;
    discard: () => Promise<boolean>;
  };
  onFailed: () => void;
}) {
  return createRecordingChangeConfirm({
    allowed: options.recording.canDiscard,
    change: async () => {
      const interaction = beginInteraction('call.recording.discard');
      try {
        return await interaction.span.run(options.recording.discard);
      } finally {
        interaction.end();
      }
    },
    onFailed: options.onFailed,
  });
}
