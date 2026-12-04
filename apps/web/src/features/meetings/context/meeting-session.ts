import type { CallMediaPath } from '@channel/Call/CallSessionController';
import type { BackgroundEffect } from '@core/media/background-effect';
import type { Accessor } from 'solid-js';
import type { MeetingSessionLifecycle } from './meeting-session-lifecycle';

export type MeetingCredentials = {
  callId: string;
  channelId: string | null;
  roomName: string;
  serverUrl: string;
  token: string;
  participantId: string;
  shareToken: string | null;
  started: boolean;
  /** Whether the call is recorded and transcribed. */
  recordingEnabled: boolean;
  /** Whether this participant must agree to be recorded before publishing. */
  consentRequired: boolean;
  /** Whether this participant may stop the recording (its owner). */
  canStopRecording: boolean;
  /** Whether the owner stopped the recording; it may resume. */
  recordingStopped: boolean;
  /** Whether this participant may resume the stopped recording (its owner). */
  canResumeRecording: boolean;
  /** Whether the owner deleted what it recorded when they stopped it. */
  recordingDiscarded: boolean;
};

/** Live waiting-room capture tracks; whoever holds them must stop them. */
export type MeetingLocalTracks = {
  microphone?: MediaStreamTrack;
  camera?: MediaStreamTrack;
};

export type MeetingMediaDiagnostics = {
  setupId: string;
  microphone:
    | 'not_requested'
    | 'pending'
    | 'granted'
    | 'blocked'
    | 'failed'
    | 'cancelled';
  camera:
    | 'not_requested'
    | 'pending'
    | 'granted'
    | 'blocked'
    | 'failed'
    | 'cancelled';
};

export type MeetingMediaPreferences = {
  microphoneEnabled: boolean;
  cameraEnabled: boolean;
  microphoneDeviceId?: string;
  cameraDeviceId?: string;
  speakerDeviceId?: string;
  backgroundEffect?: BackgroundEffect;
  /** Owned by `connect` once passed; the session stops them on early exits. */
  localTracks?: MeetingLocalTracks;
};

/** The session owns only the connection it joined, including late replies. */
export type MeetingSessionCapabilities = {
  lifecycle: MeetingSessionLifecycle;
  /** Fetch browser call code during setup, without creating or connecting a call. */
  warmup?: () => Promise<void>;
  shareToken: Accessor<string>;
  isInCall: Accessor<boolean>;
  activeCallId: Accessor<string | null>;
  /** Prepare a draft before requesting credentials; stop side effects if aborted. */
  prepare?: (signal: AbortSignal) => Promise<void>;
  join: (displayName?: string) => Promise<MeetingCredentials>;
  release: (
    shareToken: string,
    token: string
  ) => Promise<{ callEnded: boolean } | void>;
  connect: (
    credentials: MeetingCredentials,
    preferences: MeetingMediaPreferences
  ) => Promise<void>;
  /** `endNativeCall: false` when the native call screen already ended it. */
  disconnect: (options?: { endNativeCall?: boolean }) => Promise<void>;
  /** Where `connect` runs the call's media; see `core/meeting-media-path.ts`. */
  mediaPath: Accessor<CallMediaPath>;
  /**
   * Native media only: calls `onEnded` with the call id when the call is hung
   * up from the native call screen. Returns the unsubscribe.
   */
  watchNativeCallEnded?: (onEnded: (callId: string) => void) => () => void;
};

export type MeetingPageState =
  | { kind: 'loading' }
  | { kind: 'unavailable' }
  | {
      kind: 'ready';
      title: string;
      scheduledStart: string | null;
      scheduledEnd: string | null;
      /** Channel-linked meetings are members-only; guests cannot join them. */
      channelId: string | null;
    };
