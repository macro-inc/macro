import type { CallRecordingPart } from '@service-call/client';
import { describe, expect, it } from 'vitest';
import {
  partAt,
  partToDownload,
  playableParts,
  recordedSpanSeconds,
  recordingGaps,
  secondsIntoPart,
} from './recording-parts';

const at = (time: string) => `2026-07-27T${time}Z`;
const ms = (time: string) => Date.parse(at(time));

const part = (
  index: number,
  startedAt: string,
  stoppedAt: string | null,
  options: { url?: string | null; recordingStartedAt?: string } = {}
): CallRecordingPart => ({
  index,
  startedAt: at(startedAt),
  stoppedAt: stoppedAt ? at(stoppedAt) : null,
  recordingStartedAt: options.recordingStartedAt
    ? at(options.recordingStartedAt)
    : null,
  recordingUrl:
    options.url === undefined ? `https://files/part-${index}.mp4` : options.url,
});

/** Stopped 18:10–18:15 and 18:20–18:30, recording to the call's end. */
const RESUMED = {
  startedAt: at('18:00:00'),
  recordingStartedAt: at('18:00:02'),
  recordingUrl: 'https://files/part-0.mp4',
  recordingParts: [
    part(0, '18:00:00', '18:10:00', { recordingStartedAt: '18:00:02' }),
    part(1, '18:15:00', '18:20:00', { recordingStartedAt: '18:15:03' }),
    part(2, '18:30:00', null),
  ],
};

describe('playableParts', () => {
  it('plays a call never stopped as its one recording', () => {
    expect(
      playableParts({
        startedAt: at('18:00:00'),
        recordingStartedAt: at('18:00:02'),
        recordingUrl: 'https://files/recording.mp4',
        recordingParts: [],
      })
    ).toEqual([
      {
        index: 0,
        url: 'https://files/recording.mp4',
        anchorMs: ms('18:00:02'),
        startedMs: ms('18:00:02'),
        stoppedMs: null,
      },
    ]);
    expect(
      playableParts({
        startedAt: at('18:00:00'),
        recordingStartedAt: null,
        recordingUrl: null,
        recordingParts: [],
      })
    ).toEqual([]);
  });

  it('plays each part with a file, anchored on its recorder', () => {
    const parts = playableParts(RESUMED);
    expect(parts.map((each) => [each.index, each.anchorMs])).toEqual([
      [0, ms('18:00:02')],
      [1, ms('18:15:03')],
      // No recorder start known: the part's own start.
      [2, ms('18:30:00')],
    ]);
  });

  it('skips a part whose file is not ready', () => {
    const parts = playableParts({
      ...RESUMED,
      recordingParts: [
        RESUMED.recordingParts[0],
        part(1, '18:15:00', null, { url: null }),
      ],
    });
    expect(parts.map((each) => each.index)).toEqual([0]);
  });

  it('plays part 0 from the call’s own file while its row has none', () => {
    // A server older than parts finished part 0's recorder: it wrote the
    // file to the call's row alone.
    const [first] = playableParts({
      ...RESUMED,
      recordingParts: [
        part(0, '18:00:00', '18:10:00', { url: null }),
        RESUMED.recordingParts[1],
      ],
    });
    expect(first).toMatchObject({
      index: 0,
      url: 'https://files/part-0.mp4',
      anchorMs: ms('18:00:02'),
    });
  });
});

describe('partToDownload', () => {
  it('saves the part that plays, numbered as its tab is', () => {
    expect(partToDownload(RESUMED, 1)).toMatchObject({
      number: 2,
      part: { index: 1, url: 'https://files/part-1.mp4' },
    });
    expect(partToDownload(RESUMED, 9)?.number).toBe(3);
  });

  it('saves the whole recording of a call never stopped', () => {
    expect(
      partToDownload({ ...RESUMED, recordingParts: [] }, 0)
    ).toBeUndefined();
  });
});

describe('recordingGaps', () => {
  it('lists each stop until the next resume', () => {
    expect(recordingGaps(RESUMED)).toEqual([
      { fromMs: ms('18:10:00'), toMs: ms('18:15:00') },
      { fromMs: ms('18:20:00'), toMs: ms('18:30:00') },
    ]);
    expect(recordingGaps({ recordingParts: [] })).toEqual([]);
  });
});

describe('partAt and secondsIntoPart', () => {
  const parts = playableParts(RESUMED);

  it('finds the part a moment was recorded in, and the one before a gap', () => {
    expect(partAt(parts, ms('18:05:00'))).toBe(0);
    expect(partAt(parts, ms('18:12:00'))).toBe(0);
    expect(partAt(parts, ms('18:16:00'))).toBe(1);
    expect(partAt(parts, ms('18:45:00'))).toBe(2);
    expect(partAt(parts, ms('17:59:00'))).toBe(0);
  });

  it('counts seconds into a part from its first frame', () => {
    const [, second] = parts;
    expect(secondsIntoPart(second, ms('18:16:03'))).toBe(60);
    expect(secondsIntoPart(second, ms('18:15:00'))).toBe(0);
  });
});

describe('recordedSpanSeconds', () => {
  it('spans from the first part to the last stop or the call end', () => {
    const parts = playableParts(RESUMED);
    expect(recordedSpanSeconds(parts, at('18:40:02'))).toBe(40 * 60);
    expect(recordedSpanSeconds(parts.slice(0, 1), at('18:40:02'))).toBe(
      undefined
    );
  });
});
