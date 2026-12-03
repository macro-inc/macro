import { describe, expect, it } from 'vitest';
import { createRecordingConsent } from '../primitives/create-recording-consent';

const ASKS = { recordingEnabled: true, consentRequired: true };
const RECORDED = { recordingEnabled: true, consentRequired: false };
const NOT_RECORDED = { recordingEnabled: false, consentRequired: false };

describe('a call that does not ask for consent', () => {
  it('lets the participant publish at once and says whether it is recorded', () => {
    const consent = createRecordingConsent();

    consent.connecting({ callId: 'call-1', ...RECORDED });
    consent.connecting({ callId: 'call-2', ...NOT_RECORDED });

    expect(consent.hasConsent('call-1')).toBe(true);
    expect(consent.recorded('call-1')).toBe(true);
    expect(consent.hasConsent('call-2')).toBe(true);
    expect(consent.recorded('call-2')).toBe(false);
    expect(consent.noticeOpen('call-1')).toBe(false);
  });

  it('reads a call it never heard a join answer for as unrecorded', () => {
    const consent = createRecordingConsent();

    expect(consent.recorded('call-1')).toBe(false);
    expect(consent.hasConsent(null)).toBe(false);
  });
});

describe('a call that asks for consent', () => {
  it('publishes nothing until the participant agrees, then their join defaults', () => {
    const consent = createRecordingConsent();
    consent.connecting({ callId: 'call-1', ...ASKS });

    expect(consent.hasConsent('call-1')).toBe(false);
    consent.joined('call-1', { microphone: true, camera: false });
    expect(consent.noticeOpen('call-1')).toBe(true);

    expect(consent.consent('call-1')).toEqual({
      microphone: true,
      camera: false,
    });
    expect(consent.hasConsent('call-1')).toBe(true);
    expect(consent.noticeOpen('call-1')).toBe(false);
  });

  it('forgets the join defaults on Stay muted and agrees to only what was tried next', () => {
    const consent = createRecordingConsent();
    consent.connecting({ callId: 'call-1', ...ASKS });
    consent.joined('call-1', { microphone: true, camera: false });

    consent.decline();
    expect(consent.noticeOpen('call-1')).toBe(false);
    expect(consent.hasConsent('call-1')).toBe(false);

    consent.attempted('call-1', 'camera');
    expect(consent.noticeOpen('call-1')).toBe(true);
    expect(consent.consent('call-1')).toEqual({
      microphone: false,
      camera: true,
    });
  });

  it('turns nothing on for a screen share tried before consent', () => {
    const consent = createRecordingConsent();
    consent.connecting({ callId: 'call-1', ...ASKS });
    consent.joined('call-1', { microphone: false, camera: false });
    consent.decline();

    consent.attempted('call-1');

    expect(consent.noticeOpen('call-1')).toBe(true);
    expect(consent.consent('call-1')).toEqual({
      microphone: false,
      camera: false,
    });
  });

  it('keeps a participant who stayed muted listening through a reconnect', () => {
    const consent = createRecordingConsent();
    consent.connecting({ callId: 'call-1', ...ASKS });
    consent.joined('call-1', { microphone: true, camera: false });
    consent.decline();

    consent.joined('call-1', { microphone: true, camera: false }, true);
    expect(consent.noticeOpen('call-1')).toBe(false);
    expect(consent.hasConsent('call-1')).toBe(false);

    // A new join, unlike a reconnect, asks again.
    consent.joined('call-1', { microphone: true, camera: false });
    expect(consent.noticeOpen('call-1')).toBe(true);
  });

  it('remembers consent for that call only', () => {
    const consent = createRecordingConsent();
    consent.connecting({ callId: 'call-1', ...ASKS });
    consent.joined('call-1', { microphone: true, camera: false });
    consent.consent('call-1');

    consent.connecting({ callId: 'call-2', ...ASKS });
    consent.joined('call-2', { microphone: false, camera: true });

    expect(consent.hasConsent('call-1')).toBe(true);
    expect(consent.hasConsent('call-2')).toBe(false);
    expect(consent.noticeOpen('call-1')).toBe(false);
    expect(consent.noticeOpen('call-2')).toBe(true);
    expect(consent.consent('call-2')).toEqual({
      microphone: false,
      camera: true,
    });
  });

  it('follows the latest join answer for the call', () => {
    const consent = createRecordingConsent();
    consent.connecting({ callId: 'call-1', ...ASKS });
    expect(consent.hasConsent('call-1')).toBe(false);

    consent.connecting({ callId: 'call-1', ...RECORDED });

    expect(consent.hasConsent('call-1')).toBe(true);
    expect(consent.recorded('call-1')).toBe(true);
  });
});
