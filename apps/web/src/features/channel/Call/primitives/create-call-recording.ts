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
  createMemo,
  createSignal,
  on,
  onCleanup,
  untrack,
} from 'solid-js';
import type { CallSessionConnectMetadata } from '../CallSessionController';
import { LK_ROOM_EVENT } from '../livekit-loader';

type ConnectWithToken = (
  token: CallTokenResponse,
  metadata?: CallSessionConnectMetadata
) => Promise<void>;

/**
 * Whether the active call is recorded: `recording` while it is, `stopped`
 * while its owner has stopped it (they may resume it), `off` when it never was
 * (or there is no call).
 */
export type CallRecordingStatus =
  | 'off'
  | 'recording'
  | 'stopped'
  // Stopped after its owner deleted everything it had recorded: nothing is
  // kept, and they may start it again.
  | 'discarded';

/**
 * A change the owner asks for: stop or resume the recording, or stop it and
 * delete what it recorded.
 */
export type RecordingChangeKind = 'stop' | 'resume' | 'discard';

/** Nothing is recorded now, and the owner may record again. */
function isHeld(status: CallRecordingStatus) {
  return status === 'stopped' || status === 'discarded';
}

const CHANGE_TARGET: Record<RecordingChangeKind, CallRecordingStatus> = {
  stop: 'stopped',
  resume: 'recording',
  discard: 'discarded',
};

type JoinedRecording = {
  callId: string;
  status: CallRecordingStatus;
  /** This participant owns the call, so they stop and resume it. */
  owner: boolean;
  /**
   * The owner's own stop or resume while the server hasn't yet said it
   * happened: `status` already shows what it will be.
   */
  pending: RecordingChangeKind | null;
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
 * when the owner stops (`{"recordingStopped":true,"resumeFailed":…}`) or
 * resumes it (`{"recordingStopped":false,"consentRequired":…}`); `null` for a
 * room whose recording was never stopped, or metadata that isn't the
 * server's. `resumeFailed`: the server stopped it again because a resume's
 * recorder or agent would not start.
 */
export type RoomRecording =
  | { kind: 'stopped'; resumeFailed: boolean }
  // `{"recordingStopped":true,"recordingDiscarded":true}`: the owner stopped
  // it and deleted what it recorded.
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
  const {
    recordingStopped,
    consentRequired,
    resumeFailed,
    recordingDiscarded,
  } = parsed as {
    recordingStopped?: unknown;
    consentRequired?: unknown;
    resumeFailed?: unknown;
    recordingDiscarded?: unknown;
  };
  if (recordingStopped === true && recordingDiscarded === true)
    return { kind: 'discarded' };
  if (recordingStopped === true)
    return { kind: 'stopped', resumeFailed: resumeFailed === true };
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
 *
 * The owner's own stop or resume shows at once, `pending` until the server
 * answers or the room says it happened, and goes back when the server
 * refuses it. The room and the participant events decide in the end.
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
  /**
   * Tells the owner a resume the server had answered was taken back: its
   * recorder or agent would not start, so it stopped the recording again.
   */
  onResumeFailed?: () => void;
}) {
  const [joined, setJoined] = createSignal<JoinedRecording | null>(null);
  // The change whose request is out: a failure it answers is reported by
  // whoever made it, not again by the room.
  let requesting: RecordingChangeKind | null = null;
  // What the owner's own delete stopped: a recording that ran is a stop.
  let discardedFrom: CallRecordingStatus | null = null;

  const markStopped = (callId: string, resumeFailed = false) => {
    const current = joined();
    if (!current || current.callId !== callId) return;
    if (current.status === 'stopped') {
      // The owner's own stop, now heard of.
      if (current.pending !== 'stop') return;
      setJoined({ ...current, pending: null });
      options.onStopped?.(callId);
      return;
    }
    if (current.status !== 'recording') return;
    setJoined({ ...current, status: 'stopped', pending: null });
    options.onStopped?.(callId);
    if (resumeFailed && current.owner && requesting !== 'resume')
      options.onResumeFailed?.();
  };

  const markResumed = (callId: string, consentRequired: boolean) => {
    const current = joined();
    if (!current || current.callId !== callId) return;
    if (current.status === 'recording') {
      // The owner's own resume, now heard of.
      if (current.pending !== 'resume') return;
      setJoined({ ...current, pending: null });
      options.onResumed?.(callId, false);
      return;
    }
    if (!isHeld(current.status)) return;
    setJoined({ ...current, status: 'recording', pending: null });
    options.onResumed?.(callId, consentRequired && !current.owner);
  };

  /**
   * The owner stopped the recording and deleted what it had recorded, from
   * recording or from stopped. Nothing is recorded now, as after a stop.
   */
  const markDiscarded = (callId: string) => {
    const current = joined();
    if (!current || current.callId !== callId) return;
    if (current.status === 'discarded') {
      // The owner's own delete, now heard of.
      if (current.pending !== 'discard') return;
      setJoined({ ...current, pending: null });
      if (discardedFrom === 'recording') options.onStopped?.(callId);
      discardedFrom = null;
      return;
    }
    if (current.status !== 'recording' && current.status !== 'stopped') return;
    setJoined({ ...current, status: 'discarded', pending: null });
    // A pending stop or resume only shows what it will be: the recording
    // ran until now only if a stop, or nothing, was pending.
    const wasRecording =
      current.pending === 'stop' ||
      (current.pending === null && current.status === 'recording');
    if (wasRecording) options.onStopped?.(callId);
  };

  /** Follow what the active room's metadata says about the recording. */
  const readRoom = () => {
    const room = options.room();
    const callId = options.activeCallId();
    if (!room || !callId) return;
    const said = roomRecording(room.metadata);
    if (said?.kind === 'stopped') markStopped(callId, said.resumeFailed);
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
      pending: null,
    });
    // A stop or resume between the token and the connect changed the
    // room's metadata before anything here listened for the call.
    readRoom();
  };

  const current = () => {
    const value = joined();
    return value && value.callId === options.activeCallId() ? value : null;
  };

  const status = (): CallRecordingStatus => current()?.status ?? 'off';
  const owner = () => current()?.owner === true;
  const pending = () => current()?.pending ?? null;

  /**
   * Show the owner's `change` at once and ask the server for it. Answers
   * whether the recording is now as the change says: the server's answer,
   * unless the room said otherwise first. A refused change goes back.
   */
  const change = async (
    value: JoinedRecording,
    kind: RecordingChangeKind,
    request: (callId: string) => Promise<Result<unknown, unknown>>
  ) => {
    const callId = value.callId;
    const target = CHANGE_TARGET[kind];
    if (kind === 'discard') discardedFrom = value.status;
    setJoined({ ...value, status: target, pending: kind });
    requesting = kind;
    const result = await Telemetry.span(
      `call.recording.${kind}`,
      async (span) => {
        span.setAttr('call.id', callId);
        const response = await request(callId);
        const done = kind === 'resume' ? 'resumed' : target;
        span.setAttr('outcome', response.isOk() ? done : 'failed');
        return response;
      }
    );
    requesting = null;
    const now = joined();
    if (!now || now.callId !== callId) return result.isOk();
    // The room already said how it ended; a delete stopped it too.
    if (now.pending !== kind)
      return (
        now.status === target || (kind === 'stop' && now.status === 'discarded')
      );
    if (result.isErr()) {
      setJoined({ ...now, status: value.status, pending: null });
      return false;
    }
    if (kind === 'stop') markStopped(callId);
    else if (kind === 'discard') markDiscarded(callId);
    else markResumed(callId, false);
    return true;
  };

  /**
   * Stop the active call's recording; only its owner may. Answers whether it
   * is stopped now, also when it already was.
   */
  const stop = async () => {
    const value = current();
    if (value?.status === 'stopped') return true;
    if (value?.status !== 'recording' || !value.owner || value.pending)
      return false;
    return await change(value, 'stop', options.stopCallRecording);
  };

  /**
   * Resume the active call's stopped recording; only its owner may. Answers
   * whether it records now, also when it already did. The server answers
   * once everyone was told, before the recorder and the agent start; when
   * either won't, it stops the recording again and the room says so
   * (`resumeFailed`).
   */
  const resume = async () => {
    const value = current();
    if (value?.status === 'recording') return true;
    if (!value || !isHeld(value.status) || !value.owner || value.pending)
      return false;
    return await change(value, 'resume', options.resumeCallRecording);
  };

  /**
   * Stop the active call's recording and delete everything it recorded,
   * transcript included, for everyone; only its owner may, while it records
   * or is stopped. Answers whether it is deleted now, also when it already
   * was. It shows at once, as a stop does.
   */
  const discard = async () => {
    const value = current();
    if (value?.status === 'discarded') return true;
    if (!value || !value.owner || value.pending) return false;
    if (value.status !== 'recording' && value.status !== 'stopped')
      return false;
    return await change(value, 'discard', options.discardCallRecording);
  };

  return {
    connectWithToken,
    status,
    pending,
    canStop: () => status() === 'recording' && owner() && !pending(),
    canResume: () => isHeld(status()) && owner() && !pending(),
    canDiscard: () =>
      (status() === 'recording' || status() === 'stopped') &&
      owner() &&
      !pending(),
    stop,
    resume,
    discard,
    markStopped,
    markResumed,
    markDiscarded,
  };
}

/**
 * The owner's confirm before stopping or resuming the recording, from the
 * pill or the More menu: opens only while they may make the change, closes
 * as soon as they confirm (the pill shows the change pending), and reports a
 * change that failed.
 */
export function createRecordingChangeConfirm(options: {
  allowed: Accessor<boolean>;
  change: () => Promise<boolean>;
  onFailed: () => void;
}) {
  const [open, setOpenState] = createSignal(false);
  const setOpen = (value: boolean) => setOpenState(value && options.allowed());
  const confirm = async () => {
    const allowed = options.allowed();
    setOpenState(false);
    if (!allowed) return;
    const changed = await options.change();
    if (!changed) options.onFailed();
  };
  return {
    open,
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

/**
 * Whether the owner's resume confirm starts a new recording (after a delete)
 * or resumes one, as it was when the confirm opened: confirming changes the
 * recording at once, while the dialog is still closing.
 */
export function createResumeConfirmKind(
  open: Accessor<boolean>,
  discarded: Accessor<boolean>
) {
  return createMemo<'start' | 'resume'>((previous = 'resume') => {
    if (!open()) return previous;
    return untrack(discarded) ? 'start' : 'resume';
  });
}

/**
 * The owner's changes to the call's recording, each behind its confirm:
 * stop, resume (or start, after a delete) and stop and delete. Each action is
 * offered while they may make it, and stop and resume also while the other
 * waits for the server, so the control keeps its place through their own
 * change. `requestFrom` wraps each request, to note where it came from.
 */
export function createOwnerRecordingChanges(options: {
  recording: {
    status: Accessor<CallRecordingStatus>;
    pending: Accessor<RecordingChangeKind | null>;
    canStop: Accessor<boolean>;
    stop: () => Promise<boolean>;
    canResume: Accessor<boolean>;
    resume: () => Promise<boolean>;
    canDiscard: Accessor<boolean>;
    discard: () => Promise<boolean>;
  };
  onStopFailed: () => void;
  onResumeFailed: () => void;
  onDiscardFailed: () => void;
  requestFrom?: (request: () => void) => () => void;
}) {
  const recording = options.recording;
  const stop = createRecordingChangeConfirm({
    allowed: recording.canStop,
    change: recording.stop,
    onFailed: options.onStopFailed,
  });
  const resume = createRecordingChangeConfirm({
    allowed: recording.canResume,
    change: recording.resume,
    onFailed: options.onResumeFailed,
  });
  const discard = createRecordingDiscardConfirm({
    recording,
    onFailed: options.onDiscardFailed,
  });
  const resumeKind = createResumeConfirmKind(
    resume.open,
    () => recording.status() === 'discarded'
  );
  const from = (request: () => void) =>
    options.requestFrom ? options.requestFrom(request) : request;
  return {
    stop,
    resume,
    discard,
    /** Whether the resume confirm resumes the recording or starts a new one. */
    resumeKind,
    stopAction: () =>
      recording.canStop() || recording.pending() === 'resume'
        ? from(stop.request)
        : undefined,
    resumeAction: () =>
      recording.canResume() ||
      recording.pending() === 'stop' ||
      recording.pending() === 'discard'
        ? from(resume.request)
        : undefined,
    discardAction: () =>
      recording.canDiscard() ? from(discard.request) : undefined,
  };
}
