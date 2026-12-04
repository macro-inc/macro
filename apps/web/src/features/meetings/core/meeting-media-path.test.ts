import { describe, expect, it } from 'vitest';
import {
  meetingConnectMetadata,
  meetingMayAskConsent,
  meetingMediaPath,
} from './meeting-media-path';

describe('meeting media path', () => {
  it.each([
    {
      nativeIosCalls: true,
      member: true,
      channelId: null,
      mayAskConsent: false,
      path: 'native',
    },
    {
      nativeIosCalls: true,
      member: false,
      channelId: null,
      mayAskConsent: false,
      path: 'browser',
    },
    {
      nativeIosCalls: true,
      member: true,
      channelId: 'channel-1',
      mayAskConsent: false,
      path: 'browser',
    },
    {
      nativeIosCalls: false,
      member: true,
      channelId: null,
      mayAskConsent: false,
      path: 'browser',
    },
    {
      nativeIosCalls: true,
      member: true,
      channelId: null,
      mayAskConsent: true,
      path: 'browser',
    },
  ] as const)(
    'uses $path media (iOS app=$nativeIosCalls, member=$member, channel=$channelId, consent=$mayAskConsent)',
    ({ path, ...meeting }) => {
      expect(meetingMediaPath(meeting)).toBe(path);
    }
  );

  it.each([
    {
      consentRequired: true,
      recordingStopped: false,
      canResumeRecording: false,
      recordingDiscarded: false,
      asks: true,
    },
    {
      consentRequired: false,
      recordingStopped: false,
      canResumeRecording: false,
      recordingDiscarded: false,
      asks: false,
    },
    // A stopped recording's resume may ask anyone but its owner.
    {
      consentRequired: false,
      recordingStopped: true,
      canResumeRecording: false,
      recordingDiscarded: false,
      asks: true,
    },
    {
      consentRequired: false,
      recordingStopped: true,
      canResumeRecording: true,
      recordingDiscarded: false,
      asks: false,
    },
  ])(
    'may ask for recording consent: $asks (asks=$consentRequired, stopped=$recordingStopped, owner=$canResumeRecording)',
    ({ asks, ...credentials }) => {
      expect(meetingMayAskConsent(credentials)).toBe(asks);
    }
  );

  it('keys native meetings by call and names them on the call screen', () => {
    expect(
      meetingConnectMetadata('native', {
        callId: '01A1F517-3048-7A99-AFA9-5DE4B147BF2F',
        title: '  ',
      })
    ).toEqual({
      nativeCallKey: 'meeting:01a1f517-3048-7a99-afa9-5de4b147bf2f',
      channelTitle: 'Call',
    });
    expect(
      meetingConnectMetadata('browser', { callId: 'call-1', title: 'Sync' })
    ).toEqual({ useBrowserSession: true });
  });
});
