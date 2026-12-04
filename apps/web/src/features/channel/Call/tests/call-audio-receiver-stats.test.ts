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

    // Muted for 27 s, then 3 s of speech over a lossy link, with a 0.3 s
    // dropout: 10% of what was heard, not 1% of the interval.
    inbound = {
      ...inbound,
      totalSamplesDuration: 60,
      concealedSamples: 30 * SAMPLE_RATE + 27.3 * SAMPLE_RATE,
      silentConcealedSamples: 30 * SAMPLE_RATE + 27 * SAMPLE_RATE,
      packetsReceived: 135,
      packetsLost: 15,
    };
    await nextSample();
    stop();

    expect(track).toHaveBeenCalledExactlyOnceWith(
      'call_audio_receiver_stats',
      expect.objectContaining({
        statsVersion: 2,
        sampledIntervals: 1,
        badIntervals: 1,
        maxConcealmentRate: expect.closeTo(0.1, 6),
        maxPacketLossRate: 0.1,
      })
    );
  });
});
