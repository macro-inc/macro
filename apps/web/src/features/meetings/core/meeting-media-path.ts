import type {
  CallMediaPath,
  CallSessionConnectMetadata,
} from '@channel/Call/CallSessionController';
import { meetingNativeCallKey } from '@channel/Call/native-call-key';

/**
 * Members in the iOS app run meetings on native CallKit media, like channel
 * calls, because iOS suspends the web view's media when the app is in the
 * background. Guests, the web, desktop and Android keep browser media.
 * A channel-linked meeting is its channel's own call, which the channel
 * tracks by its channel id, so it keeps browser media; joining from the
 * channel runs it natively. A call that asks this person to agree before
 * they're recorded keeps browser media too: its notice holds back their
 * media until they agree, and native media starts with the microphone on.
 */
export function meetingMediaPath(meeting: {
  member: boolean;
  channelId: string | null;
  nativeIosCalls: boolean;
  /**
   * The join answer asked for recording consent, or a stopped recording's
   * resume may ask (see `meetingMayAskConsent`).
   */
  mayAskConsent: boolean;
}): CallMediaPath {
  if (!meeting.nativeIosCalls || !meeting.member) return 'browser';
  if (meeting.mayAskConsent) return 'browser';
  return meeting.channelId === null ? 'native' : 'browser';
}

/**
 * Whether the call may ask this person to agree to be recorded: its join
 * asks now, or its recording is stopped and a resume can ask, which the join
 * answer can't tell (a stopped call's joiners get `consentRequired: false`).
 * Its owner is never asked.
 */
export function meetingMayAskConsent(credentials: {
  consentRequired: boolean;
  recordingStopped: boolean;
  canResumeRecording: boolean;
}): boolean {
  if (credentials.consentRequired) return true;
  return credentials.recordingStopped && !credentials.canResumeRecording;
}

/** How a meeting asks the call session for the media path it chose. */
export function meetingConnectMetadata(
  path: CallMediaPath,
  call: { callId: string; title: string }
): Pick<
  CallSessionConnectMetadata,
  'useBrowserSession' | 'nativeCallKey' | 'channelTitle'
> {
  if (path === 'browser') return { useBrowserSession: true };
  return {
    nativeCallKey: meetingNativeCallKey(call.callId),
    // The system call screen shows the key when there is no title.
    channelTitle: call.title.trim() || 'Call',
  };
}
