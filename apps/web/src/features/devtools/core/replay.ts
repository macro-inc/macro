import type { eventWithTime } from '@posthog/rrweb';
import { z } from 'zod';

/**
 * The id a capture file's client answers for besides the file's own sources.
 * Its snapshot is the recording, its events are every source's events.
 */
export const REPLAY_SOURCE = 'replay';

/**
 * rrweb's Meta event and one full snapshot. It replays nothing from fewer
 * events, and a still holds only these: one frame, with no time to play.
 */
export const STILL_EVENTS = 2;

/** rrweb checks the rest of an event itself: its Replayer skips one it cannot apply. */
const recordedEvent = z.custom<eventWithTime>(
  (value) =>
    z.object({ type: z.number(), timestamp: z.number() }).safeParse(value)
      .success
);

/** The `replay` snapshot. The tab parses it: only a capture file's client has one. */
export const replaySnapshotSchema = z.object({
  /** rrweb events, oldest first. */
  rrweb: z.array(recordedEvent),
});
