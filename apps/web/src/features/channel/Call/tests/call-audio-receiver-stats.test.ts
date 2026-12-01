import type { Room } from 'livekit-client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

const track = vi.fn();

vi.mock('@app/lib/analytics/analytics', () => ({ analytics: { track } }));
vi.mock('livekit-client', () => ({
  Track: {
    Source: { Microphone: 'microphone' },
    Kind: { Audio: 'audio' },
  },
}));

const { startReceiverStatsSampling } = await import(
  '../call-audio-receiver-stats'
);

const SAMPLE_RATE = 48_000;

type Inbound = {
  totalSamplesDuration: number;
  concealedSamples: number;
  silentConcealedSamples: number;
  packetsReceived: number;
  packetsLost: number;
  jitter: number;
};

function roomHearing(inbound: () => Inbound) {
  const receiver = {
    getStats: async () =>
      new Map([
        ['transport', { type: 'transport' }],
        ['in', { type: 'inbound-rtp', ...inbound() }],
      ]),
  };
  const participant = {
    identity: 'remote',
    isAgent: false,
    getTrackPublication: () => ({ track: { kind: 'audio', receiver } }),
  };
  return {
    remoteParticipants: new Map([['remote', participant]]),
  } as unknown as Room;
}

async function nextSample() {
  await vi.advanceTimersByTimeAsync(30_000);
}

describe('call audio receiver stats', () => {
  beforeEach(() => {
    vi.useFakeTimers();
    track.mockReset();
  });
  afterEach(() => vi.useRealTimers());

  it('counts audible dropouts and packet loss, not a muted speaker', async () => {
    let inbound: Inbound = {
      totalSamplesDuration: 0,
      concealedSamples: 0,
      silentConcealedSamples: 0,
      packetsReceived: 0,
      packetsLost: 0,
      jitter: 0.01,
    };
    const stop = startReceiverStatsSampling(
      roomHearing(() => inbound),
      { channelId: 'channel-1', callId: 'call-1' }
    );
    await nextSample();

    // The speaker is muted for a whole interval: the decoder conceals
    // silence the entire time and no packets arrive.
    inbound = {
      ...inbound,
      totalSamplesDuration: 30,
      concealedSamples: 30 * SAMPLE_RATE,
      silentConcealedSamples: 30 * SAMPLE_RATE,
    };
    await nextSample();

    // They speak over a lossy link: 10% of the audio is concealed.
    inbound = {
      ...inbound,
      totalSamplesDuration: 60,
      concealedSamples: 33 * SAMPLE_RATE,
      packetsReceived: 1_350,
      packetsLost: 150,
    };
    await nextSample();
    stop();

    expect(track).toHaveBeenCalledExactlyOnceWith(
      'call_audio_receiver_stats',
      expect.objectContaining({
        sampledIntervals: 2,
        badIntervals: 1,
        maxConcealmentRate: 0.1,
        maxPacketLossRate: 0.1,
      })
    );
  });
});
