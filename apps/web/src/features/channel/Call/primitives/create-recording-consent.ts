import { createStore } from 'solid-js/store';

/** What to publish once the participant agrees to be recorded. */
export type ConsentedMedia = {
  microphone: boolean;
  camera: boolean;
};

type RecordingConsentState = {
  /** Calls this participant agreed to be recorded in, this app session. */
  consentedCallIds: string[];
  /** The call whose recording notice is showing. */
  noticeCallId: string | null;
  /** Media to publish on consent, for the call awaiting it. */
  pending: { callId: string; media: ConsentedMedia } | null;
};

/**
 * Every call is recorded and transcribed, so nothing is published until the
 * participant agrees, once per call. Until then the call owner asks here
 * before publishing anything and shows the notice when this says no.
 */
export function createRecordingConsent() {
  const [state, setState] = createStore<RecordingConsentState>({
    consentedCallIds: [],
    noticeCallId: null,
    pending: null,
  });

  const hasConsent = (callId: string | null) =>
    callId !== null && state.consentedCallIds.includes(callId);

  return {
    hasConsent,

    noticeOpen: (callId: string | null) =>
      callId !== null && state.noticeCallId === callId,

    /**
     * Joining a call without consent: publish nothing, remember the
     * participant's own media defaults for consent, and show the notice.
     */
    joined(callId: string, media: ConsentedMedia) {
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
      setState((current) => ({
        noticeCallId: null,
        pending: current.pending && {
          callId: current.pending.callId,
          media: { microphone: false, camera: false },
        },
      }));
    },
  };
}
