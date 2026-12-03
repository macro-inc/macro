import { analytics } from '@app/lib/analytics/analytics';
import { fireAndForget } from '@core/util/fireAndForget';
import { type RemoteAudioTrack, type Room, Track } from 'livekit-client';

const SAMPLE_INTERVAL_MS = 30_000;
// Concealment is the perceptual metric for "muddled/underwater" playback:
// the share of decoded samples the decoder synthesized (packet-loss
// concealment, jitter-buffer stretch) instead of received. Above ~5% of an
// interval, degradation is clearly audible. Silent concealment is left out of
// both sides of the rate: while a remote participant is muted the decoder
// conceals silence, which read as 100% "bad" and hid real dropouts behind
// mutes, and counting muted time would dilute a short burst of real loss.
const BAD_INTERVAL_CONCEALMENT_RATE = 0.05;
// Opus decodes at 48 kHz; totalSamplesDuration is reported in seconds.
const DECODE_SAMPLE_RATE = 48_000;
// An interval needs this much non-silent playout to rate its concealment.
const MIN_AUDIBLE_SAMPLES = DECODE_SAMPLE_RATE;
// 2: concealment excludes silent concealment, and packet loss is measured
// (version 1 counted muted speakers as dropouts and always reported 0 loss).
const STATS_VERSION = 2;

type Cursor = {
  /** Concealed samples that were not silent: the dropouts a listener hears. */
  audibleConcealedSamples: number;
  silentConcealedSamples: number;
  totalSamplesDuration: number;
  packetsLost: number;
  packetsReceived: number;
};

/**
 * The receiver's inbound RTP stats. Read directly rather than through
 * `getReceiverStats()`, which leaves out `packetsLost` and `packetsReceived`,
 * so packet loss always reported 0.
 */
async function readInboundAudioStats(
  track: RemoteAudioTrack
): Promise<RTCInboundRtpStreamStats | undefined> {
  let report: RTCStatsReport | undefined;
  try {
    report = await track.receiver?.getStats();
  } catch {
    return undefined;
  }
  let inbound: RTCInboundRtpStreamStats | undefined;
  report?.forEach((stat: RTCStats) => {
    if (stat.type === 'inbound-rtp') inbound = stat as RTCInboundRtpStreamStats;
  });
  return inbound;
}

/**
 * Periodically samples remote microphone receiver stats and reports one
 * summary analytics event when stopped (room teardown). Receive-side decode
 * artifacts never show up in capture-side logs, so without this signal a
 * "muddled voices" report can't be split between network concealment and
 * over-eager noise suppression.
 */
export function startReceiverStatsSampling(
  room: Room,
  context: { channelId: string; callId?: string }
): () => void {
  const cursors = new Map<string, Cursor>();
  let sampledIntervals = 0;
  let badIntervals = 0;
  let maxConcealmentRate = 0;
  let maxPacketLossRate = 0;
  let maxJitter = 0;

  async function sampleTrack(identity: string, track: RemoteAudioTrack) {
    const stats = await readInboundAudioStats(track);
    if (!stats) return;

    const prev = cursors.get(identity);
    const cursor: Cursor = {
      audibleConcealedSamples:
        (stats.concealedSamples ?? 0) - (stats.silentConcealedSamples ?? 0),
      silentConcealedSamples: stats.silentConcealedSamples ?? 0,
      totalSamplesDuration: stats.totalSamplesDuration ?? 0,
      packetsLost: stats.packetsLost ?? 0,
      packetsReceived: stats.packetsReceived ?? 0,
    };
    cursors.set(identity, cursor);
    if (stats.jitter !== undefined) {
      maxJitter = Math.max(maxJitter, stats.jitter);
    }
    if (!prev) return;

    const durationDelta =
      cursor.totalSamplesDuration - prev.totalSamplesDuration;
    const concealedDelta =
      cursor.audibleConcealedSamples - prev.audibleConcealedSamples;
    const silentDelta =
      cursor.silentConcealedSamples - prev.silentConcealedSamples;
    // Counters run backwards when the receiver was replaced mid-call
    // (reconnect / resubscribe); skip that interval.
    if (durationDelta <= 0 || concealedDelta < 0 || silentDelta < 0) return;

    // A speaker muted for the whole interval leaves nothing to rate.
    const audibleSamples = durationDelta * DECODE_SAMPLE_RATE - silentDelta;
    if (audibleSamples >= MIN_AUDIBLE_SAMPLES) {
      sampledIntervals += 1;
      const concealmentRate = concealedDelta / audibleSamples;
      maxConcealmentRate = Math.max(maxConcealmentRate, concealmentRate);
      if (concealmentRate >= BAD_INTERVAL_CONCEALMENT_RATE) badIntervals += 1;
    }

    const packetsDelta = cursor.packetsReceived - prev.packetsReceived;
    const lostDelta = cursor.packetsLost - prev.packetsLost;
    if (lostDelta >= 0 && packetsDelta + lostDelta > 0) {
      maxPacketLossRate = Math.max(
        maxPacketLossRate,
        lostDelta / (packetsDelta + lostDelta)
      );
    }
  }

  function sampleAll() {
    for (const participant of room.remoteParticipants.values()) {
      if (participant.isAgent) continue;
      const track = participant.getTrackPublication(
        Track.Source.Microphone
      )?.track;
      if (!track || track.kind !== Track.Kind.Audio) continue;
      fireAndForget(
        sampleTrack(participant.identity, track as RemoteAudioTrack),
        'channel-call'
      );
    }
  }

  const timer = setInterval(sampleAll, SAMPLE_INTERVAL_MS);

  let stopped = false;
  return () => {
    if (stopped) return;
    stopped = true;
    clearInterval(timer);
    // Nothing sampled means a short or empty call — no event to send.
    if (sampledIntervals === 0) return;
    analytics.track('call_audio_receiver_stats', {
      channelId: context.channelId,
      callId: context.callId,
      statsVersion: STATS_VERSION,
      sampledIntervals,
      badIntervals,
      maxConcealmentRate,
      maxPacketLossRate,
      maxJitter,
    });
  };
}
