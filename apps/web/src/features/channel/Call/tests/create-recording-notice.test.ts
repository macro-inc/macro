import type { CallTokenResponse } from '@service-call/client';
import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import { createRecordingNotice } from '../primitives/create-recording-notice';

const token = (recordingNotice: boolean): CallTokenResponse => ({
  callId: 'call-1',
  channelId: null,
  roomName: 'room-1',
  serverUrl: 'wss://example.com',
  token: 'rtc-token',
  participantId: 'macro|guest@example.com',
  started: false,
  shareToken: null,
  recordingNotice,
});

function setup(connect: () => Promise<void> = async () => {}) {
  return createRoot((dispose) => {
    const [activeCallId, setActiveCallId] = createSignal<string | null>(null);
    const notice = createRecordingNotice({
      connect: async (joined) => {
        await connect();
        setActiveCallId(joined.callId);
      },
      activeCallId,
    });
    return { notice, setActiveCallId, dispose };
  });
}

describe('createRecordingNotice', () => {
  it('opens once a participant is in a call whose owner asked for it', async () => {
    const { notice, dispose } = setup();
    expect(notice.open()).toBe(false);

    await notice.connectWithToken(token(true));
    expect(notice.open()).toBe(true);

    notice.dismiss();
    expect(notice.open()).toBe(false);
    dispose();
  });

  it('stays closed when the owner did not ask, or on a rejoin', async () => {
    const quiet = setup();
    await quiet.notice.connectWithToken(token(false));
    expect(quiet.notice.open()).toBe(false);
    quiet.dispose();

    const rejoin = setup();
    await rejoin.notice.connectWithToken(token(true), { recovery: true });
    expect(rejoin.notice.open()).toBe(false);
    rejoin.dispose();
  });

  it('stays closed when the join fails, and closes once the call is over', async () => {
    const failed = setup(async () => {
      throw new Error('could not connect');
    });
    await expect(failed.notice.connectWithToken(token(true))).rejects.toThrow();
    expect(failed.notice.open()).toBe(false);
    failed.dispose();

    const ended = setup();
    await ended.notice.connectWithToken(token(true));
    ended.setActiveCallId(null);
    expect(ended.notice.open()).toBe(false);
    ended.dispose();
  });
});
