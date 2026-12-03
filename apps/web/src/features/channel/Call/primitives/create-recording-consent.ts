import type { CallTokenResponse } from '@service-call/client';
import { createStore } from 'solid-js/store';

/** What to publish once the participant agrees to be recorded. */
type ConsentedMedia = {
  microphone: boolean;
  camera: boolean;
};

/** How the joined call's recording applies to this participant. */
type CallRecording = {
  callId: string;
  /** The call is recorded and transcribed. */
  recorded: boolean;
  /** The call's owner asks this participant to agree before publishing. */
  consentRequired: boolean;
};

type RecordingConsentState = {
  /** Each call joined this app session, as its latest join answer said. */
  recordings: CallRecording[];
  /** Calls this participant agreed to be recorded in, this app session. */
  consentedCallIds: string[];
  /** Calls this participant chose to stay muted in, this app session. */
  declinedCallIds: string[];
  /** The call whose recording notice is showing. */
  noticeCallId: string | null;
  /** Media to publish on consent, for the call awaiting it. */
  pending: { callId: string; media: ConsentedMedia } | null;
};

/**
 * A call's owner can ask everyone else to agree to be recorded before they
 * publish anything; the join answer says whether this participant is asked.
 * In such a call nothing is published until they agree, once per call:
 * `CallContext` asks here before publishing anything and shows the notice
 * when this says no. Every other call publishes as it always did.
 */
export function createRecordingConsent() {
  const [state, setState] = createStore<RecordingConsentState>({
    recordings: [],
    consentedCallIds: [],
    declinedCallIds: [],
    noticeCallId: null,
    pending: null,
  });

  const recordingOf = (callId: string | null) =>
    state.recordings.find((recording) => recording.callId === callId);

  /** Whether this participant may publish into the call. */
  const hasConsent = (callId: string | null) => {
    if (callId === null) return false;
    if (!recordingOf(callId)?.consentRequired) return true;
    return state.consentedCallIds.includes(callId);
  };

  return {
    hasConsent,

    /** Whether the call is recorded, as its join answer said. */
    recorded: (callId: string | null) => recordingOf(callId)?.recorded === true,

    noticeOpen: (callId: string | null) =>
      callId !== null && state.noticeCallId === callId,

    /** Joining a call: keep what its join answer says about its recording. */
    connecting(
      token: Pick<
        CallTokenResponse,
        'callId' | 'recordingEnabled' | 'consentRequired'
      >
    ) {
      const recording: CallRecording = {
        callId: token.callId,
        recorded: token.recordingEnabled,
        consentRequired: token.consentRequired,
      };
      setState('recordings', (recordings) => [
        ...recordings.filter((known) => known.callId !== token.callId),
        recording,
      ]);
    },

    /**
     * Joining a call without consent: publish nothing, remember the
     * participant's own media defaults for consent, and show the notice.
     * Reconnecting to a call they chose to stay muted in keeps them listening
     * without asking again; turning something on still asks.
     */
    joined(callId: string, media: ConsentedMedia, recovery = false) {
      if (recovery && state.declinedCallIds.includes(callId)) {
        if (state.pending?.callId !== callId)
          setState('pending', {
            callId,
            media: { microphone: false, camera: false },
          });
        return;
      }
      setState({ pending: { callId, media }, noticeCallId: callId });
    },

    /**
     * Any attempt to publish before consent shows the notice again; agreeing
     * then also turns on what the participant just tried to turn on.
     */
    attempted(callId: string, device?: keyof ConsentedMedia) {
      const media =
        state.pending?.callId === callId
          ? state.pending.media
          : { microphone: false, camera: false };
      setState({
        pending: {
          callId,
          media: device ? { ...media, [device]: true } : media,
        },
        noticeCallId: callId,
      });
    },

    /**
     * The call's owner stopped its recording: nothing is recorded any more,
     * so nobody is asked to agree until it resumes. A notice still open
     * closes; the participant turns on what they want themselves.
     */
    stopped(callId: string) {
      setState((current) => ({
        recordings: current.recordings.map((recording) =>
          recording.callId === callId
            ? { ...recording, recorded: false, consentRequired: false }
            : recording
        ),
        noticeCallId:
          current.noticeCallId === callId ? null : current.noticeCallId,
        pending: current.pending?.callId === callId ? null : current.pending,
      }));
    },

    /**
     * The call's owner resumed its recording. Someone who never agreed in
     * this call (`consentRequired`, which the owner never gets) is asked
     * again before anything of theirs is published: this answers true when
     * the caller must take down what they publish now, and `media` is what
     * agreeing turns back on. Agreeing earlier in the call still counts.
     */
    resumed(
      callId: string,
      consentRequired: boolean,
      media: ConsentedMedia
    ): boolean {
      const recording: CallRecording = {
        callId,
        recorded: true,
        consentRequired,
      };
      setState('recordings', (recordings) => [
        ...recordings.filter((known) => known.callId !== callId),
        recording,
      ]);
      if (!consentRequired || state.consentedCallIds.includes(callId))
        return false;
      setState({ pending: { callId, media }, noticeCallId: callId });
      return true;
    },

    /** Records consent for the call and returns the media to publish now. */
    consent(callId: string): ConsentedMedia {
      const media =
        state.pending?.callId === callId
          ? state.pending.media
          : { microphone: false, camera: false };
      setState((current) => ({
        consentedCallIds: current.consentedCallIds.includes(callId)
          ? current.consentedCallIds
          : [...current.consentedCallIds, callId],
        noticeCallId: null,
        pending: null,
      }));
      return media;
    },

    /**
     * Listen-only: close the notice and keep everything off. The join-time
     * defaults are dropped, so a later consent turns on only what the
     * participant then tries to turn on.
     */
    decline() {
      setState((current) => {
        const callId = current.noticeCallId ?? current.pending?.callId;
        return {
          noticeCallId: null,
          declinedCallIds:
            !callId || current.declinedCallIds.includes(callId)
              ? current.declinedCallIds
              : [...current.declinedCallIds, callId],
          pending: current.pending && {
            callId: current.pending.callId,
            media: { microphone: false, camera: false },
          },
        };
      });
    },
  };
}
