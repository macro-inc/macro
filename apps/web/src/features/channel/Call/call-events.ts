import { ENABLE_CALLS } from '@core/constant/featureFlags';
import { useUserId } from '@core/context/user';
import { createConnectionWebsocketEffect } from '@service-connection/websocket';
import { parseWebsocketPayload } from '@service-connection/websocket-payload';
import { match } from 'ts-pattern';

/**
 * Single source of truth for the call events broadcast over the connection
 * gateway websocket. The wire payloads are hand-rolled `serde_json::json!`
 * literals in `crates/call/src/domain/service.rs` — there are no generated
 * types for them — so the snake_case shapes below are mirrored by hand and kept
 * private to this module. Consumers only ever see the normalized camelCase
 * events.
 */

type CallStartedWirePayload = {
  channel_id?: string;
  call_id?: string;
  created_by?: string | null;
};

type CallEndedWirePayload = {
  channel_id?: string;
  call_id?: string;
};

type CallAnsweredWirePayload = {
  channel_id?: string;
  call_id?: string;
  user_id?: string | null;
};

type CallDeclinedWirePayload = CallAnsweredWirePayload;

type CallRecordingStoppedWirePayload = {
  channel_id?: string | null;
  call_id?: string;
  resume_failed?: boolean;
};

type CallRecordingResumedWirePayload = {
  channel_id?: string | null;
  call_id?: string;
  consent_required?: boolean;
};

type CallRecordingDiscardedWirePayload = {
  channel_id?: string | null;
  call_id?: string;
  discarded_at?: string;
  discarded_by?: string;
};

type CallShareWithTeamToggledWirePayload = {
  channel_id?: string;
  call_id?: string;
  share_with_team?: boolean;
  toggled_by?: string | null;
};

/** A call was started in a channel the user is a member of. */
export type CallStartedEvent = {
  channelId: string;
  callId: string;
  createdBy: string | null;
};

/** A call ended — broadcast to every member of the channel. */
export type CallEndedEvent = {
  channelId: string;
  callId: string;
};

/**
 * The user joined a call on one of their devices. Sent only to the answering
 * user's own connections, so every other device can stop ringing.
 */
export type CallAnsweredEvent = {
  channelId: string | null;
  callId: string;
  answeredBy: string | null;
};

/**
 * The user declined a call on one of their devices (e.g. the iPhone lock
 * screen). Sent only to the declining user's own connections, so every other
 * device can stop ringing; the call keeps going for other members.
 */
export type CallDeclinedEvent = {
  channelId: string | null;
  callId: string;
  declinedBy: string | null;
};

/** A participant flipped the call's share-with-team flag. */
export type CallShareWithTeamToggledEvent = {
  channelId: string;
  callId: string;
  shareWithTeam: boolean;
  toggledBy: string | null;
};

/**
 * The call's owner stopped its recording. Sent to the Macro participants in
 * the call; guests learn it from the RTC room.
 */
export type CallRecordingStoppedEvent = {
  channelId: string | null;
  callId: string;
  /** A resume's recorder or agent would not start, so it stopped again. */
  resumeFailed: boolean;
};

/**
 * The call's owner resumed its stopped recording. Sent to the Macro
 * participants in the call; guests learn it from the RTC room.
 * `consentRequired`: whoever never agreed to be recorded in this call must
 * agree before anything of theirs is published again.
 */
export type CallRecordingResumedEvent = {
  channelId: string | null;
  callId: string;
  consentRequired: boolean;
};

/**
 * The call's owner stopped its recording and deleted what it had recorded,
 * transcript included. Sent to the Macro participants in the call; guests
 * learn it from the RTC room.
 */
export type CallRecordingDiscardedEvent = {
  channelId: string | null;
  callId: string;
  discardedAt: string | null;
  /** The user who deleted it: the call's owner. */
  discardedBy: string | null;
};

export type CallEvent =
  | ({ type: 'call_started' } & CallStartedEvent)
  | ({ type: 'call_ended' } & CallEndedEvent)
  | ({ type: 'call_answered' } & CallAnsweredEvent)
  | ({ type: 'call_declined' } & CallDeclinedEvent)
  | ({
      type: 'call_share_with_team_toggled';
    } & CallShareWithTeamToggledEvent)
  | ({ type: 'call_recording_stopped' } & CallRecordingStoppedEvent)
  | ({ type: 'call_recording_resumed' } & CallRecordingResumedEvent)
  | ({ type: 'call_recording_discarded' } & CallRecordingDiscardedEvent);

export type CallEventType = CallEvent['type'];

const CALL_EVENT_TYPES = new Set<string>([
  'call_started',
  'call_ended',
  'call_answered',
  'call_declined',
  'call_share_with_team_toggled',
  'call_recording_stopped',
  'call_recording_resumed',
  'call_recording_discarded',
]);

export function isCallEventType(type: string): type is CallEventType {
  return CALL_EVENT_TYPES.has(type);
}

/**
 * Normalizes a raw websocket frame into a typed call event, or `null` when the
 * frame is not a call event, is malformed, or is missing the identifiers every
 * consumer needs. Pure — exported for tests.
 */
export function parseCallEvent(
  type: string,
  rawData: unknown
): CallEvent | null {
  if (!isCallEventType(type)) return null;

  const payload = parseWebsocketPayload<unknown>(type, rawData);
  if (!payload || typeof payload !== 'object') return null;

  return match(type)
    .with('call_started', (eventType) => {
      const {
        channel_id: channelId,
        call_id: callId,
        created_by: createdBy,
      } = payload as CallStartedWirePayload;
      if (!channelId || !callId) return null;
      return {
        type: eventType,
        channelId,
        callId,
        createdBy: createdBy ?? null,
      };
    })
    .with('call_ended', (eventType) => {
      const { channel_id: channelId, call_id: callId } =
        payload as CallEndedWirePayload;
      if (!channelId || !callId) return null;
      return { type: eventType, channelId, callId };
    })
    .with('call_answered', (eventType) => {
      // `channel_id` is on the wire but no consumer needs it, so only the call
      // id is required here.
      const {
        channel_id: channelId,
        call_id: callId,
        user_id: answeredBy,
      } = payload as CallAnsweredWirePayload;
      if (!callId) return null;
      return {
        type: eventType,
        channelId: channelId ?? null,
        callId,
        answeredBy: answeredBy ?? null,
      };
    })
    .with('call_declined', (eventType) => {
      const {
        channel_id: channelId,
        call_id: callId,
        user_id: declinedBy,
      } = payload as CallDeclinedWirePayload;
      if (!callId) return null;
      return {
        type: eventType,
        channelId: channelId ?? null,
        callId,
        declinedBy: declinedBy ?? null,
      };
    })
    .with('call_share_with_team_toggled', (eventType) => {
      const {
        channel_id: channelId,
        call_id: callId,
        share_with_team: shareWithTeam,
        toggled_by: toggledBy,
      } = payload as CallShareWithTeamToggledWirePayload;
      if (!channelId || !callId || typeof shareWithTeam !== 'boolean') {
        return null;
      }
      return {
        type: eventType,
        channelId,
        callId,
        shareWithTeam,
        toggledBy: toggledBy ?? null,
      };
    })
    .with('call_recording_stopped', (eventType) => {
      const {
        channel_id: channelId,
        call_id: callId,
        resume_failed: resumeFailed,
      } = payload as CallRecordingStoppedWirePayload;
      if (!callId) return null;
      return {
        type: eventType,
        channelId: channelId ?? null,
        callId,
        resumeFailed: resumeFailed === true,
      };
    })
    .with('call_recording_resumed', (eventType) => {
      const {
        channel_id: channelId,
        call_id: callId,
        consent_required: consentRequired,
      } = payload as CallRecordingResumedWirePayload;
      if (!callId) return null;
      return {
        type: eventType,
        channelId: channelId ?? null,
        callId,
        // A payload that doesn't say asks again: the safe reading.
        consentRequired: consentRequired !== false,
      };
    })
    .with('call_recording_discarded', (eventType) => {
      const {
        channel_id: channelId,
        call_id: callId,
        discarded_at: discardedAt,
        discarded_by: discardedBy,
      } = payload as CallRecordingDiscardedWirePayload;
      if (!callId) return null;
      return {
        type: eventType,
        channelId: channelId ?? null,
        callId,
        discardedAt: discardedAt ?? null,
        discardedBy: discardedBy ?? null,
      };
    })
    .exhaustive();
}

type CallEventHandlers = {
  /**
   * `isFromSelf` is true when this client's user started the call, i.e. a
   * multi-device echo. The event is still delivered so consumers can update
   * shared state before deciding whether to notify.
   */
  onCallStarted?: (event: CallStartedEvent & { isFromSelf: boolean }) => void;
  onCallEnded?: (event: CallEndedEvent) => void;
  onCallAnswered?: (event: CallAnsweredEvent) => void;
  onCallDeclined?: (event: CallDeclinedEvent) => void;
  onShareWithTeamToggled?: (event: CallShareWithTeamToggledEvent) => void;
  onRecordingStopped?: (event: CallRecordingStoppedEvent) => void;
  onRecordingResumed?: (event: CallRecordingResumedEvent) => void;
  onRecordingDiscarded?: (event: CallRecordingDiscardedEvent) => void;
};

/**
 * Subscribes to the call events on the connection-gateway websocket, handling
 * the feature-flag gate, payload parsing, field validation and the answered-on-
 * another-device self-filter once for every consumer.
 *
 * Must be called during component setup, under `<UserContextProvider>`.
 */
export function createCallEventsEffect(handlers: CallEventHandlers) {
  const userId = useUserId();

  createConnectionWebsocketEffect((data) => {
    // Check the type before parsing so we don't JSON.parse every frame the app
    // receives just to discard it.
    if (!isCallEventType(data.type)) return;
    if (!ENABLE_CALLS) return;

    const event = parseCallEvent(data.type, data.data);
    if (!event) return;

    match(event)
      .with({ type: 'call_started' }, (event) => {
        handlers.onCallStarted?.({
          channelId: event.channelId,
          callId: event.callId,
          createdBy: event.createdBy,
          isFromSelf: !!event.createdBy && event.createdBy === userId(),
        });
      })
      .with({ type: 'call_ended' }, (event) => {
        handlers.onCallEnded?.({
          channelId: event.channelId,
          callId: event.callId,
        });
      })
      .with({ type: 'call_answered' }, (event) => {
        // Sent only to the answering user's connections, but guard anyway.
        if (event.answeredBy && event.answeredBy !== userId()) return;
        handlers.onCallAnswered?.({
          channelId: event.channelId,
          callId: event.callId,
          answeredBy: event.answeredBy,
        });
      })
      .with({ type: 'call_declined' }, (event) => {
        // Sent only to the declining user's connections, but guard anyway.
        if (event.declinedBy && event.declinedBy !== userId()) return;
        handlers.onCallDeclined?.({
          channelId: event.channelId,
          callId: event.callId,
          declinedBy: event.declinedBy,
        });
      })
      .with({ type: 'call_share_with_team_toggled' }, (event) => {
        handlers.onShareWithTeamToggled?.({
          channelId: event.channelId,
          callId: event.callId,
          shareWithTeam: event.shareWithTeam,
          toggledBy: event.toggledBy,
        });
      })
      .with({ type: 'call_recording_stopped' }, (event) => {
        handlers.onRecordingStopped?.({
          channelId: event.channelId,
          callId: event.callId,
          resumeFailed: event.resumeFailed,
        });
      })
      .with({ type: 'call_recording_resumed' }, (event) => {
        handlers.onRecordingResumed?.({
          channelId: event.channelId,
          callId: event.callId,
          consentRequired: event.consentRequired,
        });
      })
      .with({ type: 'call_recording_discarded' }, (event) => {
        handlers.onRecordingDiscarded?.({
          channelId: event.channelId,
          callId: event.callId,
          discardedAt: event.discardedAt,
          discardedBy: event.discardedBy,
        });
      })
      .exhaustive();
  });
}
