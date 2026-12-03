import type { CallRecord } from '@service-call/client';

/**
 * One file of a call's recording that can be played: the call's only file
 * when its owner never stopped the recording, else each recorded stretch
 * (part) that has a file, in order.
 */
export type PlayablePart = {
  /** The part's place in the call, from 0. */
  index: number;
  url: string;
  /** Wall-clock time of the file's first frame: its time 0. */
  anchorMs: number;
  /** When the stretch started and stopped (`null` while it records). */
  startedMs: number;
  stoppedMs: number | null;
};

/** A stretch between two recorded parts: nothing was recorded then. */
export type RecordingGap = { fromMs: number; toMs: number };

type RecordParts = Pick<
  CallRecord,
  'recordingParts' | 'recordingUrl' | 'recordingStartedAt' | 'startedAt'
>;

const parseMs = (value: string | null | undefined) => {
  if (!value) return null;
  const ms = Date.parse(value);
  return Number.isFinite(ms) ? ms : null;
};

/** The files of a call's recording, in the order they were recorded. */
export function playableParts(record: RecordParts): PlayablePart[] {
  const parts = record.recordingParts ?? [];
  if (parts.length === 0) {
    const url = record.recordingUrl;
    const anchorMs = parseMs(record.recordingStartedAt ?? record.startedAt);
    if (!url || anchorMs === null) return [];
    return [{ index: 0, url, anchorMs, startedMs: anchorMs, stoppedMs: null }];
  }
  return parts.flatMap((part) => {
    const startedMs = parseMs(part.startedAt);
    if (!part.recordingUrl || startedMs === null) return [];
    return [
      {
        index: part.index,
        url: part.recordingUrl,
        anchorMs: parseMs(part.recordingStartedAt) ?? startedMs,
        startedMs,
        stoppedMs: parseMs(part.stoppedAt),
      },
    ];
  });
}

/** Where the recording was stopped and then resumed, in order. */
export function recordingGaps(
  record: Pick<CallRecord, 'recordingParts'>
): RecordingGap[] {
  const parts = record.recordingParts ?? [];
  return parts.slice(1).flatMap((part, i) => {
    const fromMs = parseMs(parts[i].stoppedAt);
    const toMs = parseMs(part.startedAt);
    if (fromMs === null || toMs === null || toMs < fromMs) return [];
    return [{ fromMs, toMs }];
  });
}

/**
 * The position (in `parts`) of the part that holds wall-clock `ms`: the last
 * one that started by then, so a moment in a gap goes to the part before it.
 */
export function partAt(parts: PlayablePart[], ms: number): number {
  let found = 0;
  parts.forEach((part, position) => {
    if (part.startedMs <= ms) found = position;
  });
  return found;
}

/**
 * Seconds into `parts[position]`'s file of wall-clock `ms`, kept inside the
 * file's start.
 */
export function secondsIntoPart(part: PlayablePart, ms: number): number {
  return Math.max(0, (ms - part.anchorMs) / 1000);
}

/**
 * How long the call's recorded span runs, in seconds from the first part's
 * start: to the last part's stop, else the call's end. `undefined` for a
 * single recording, whose file's own length is the span.
 */
export function recordedSpanSeconds(
  parts: PlayablePart[],
  endedAt: string | null | undefined
): number | undefined {
  const first = parts[0];
  const last = parts.at(-1);
  if (parts.length < 2 || !first || !last) return undefined;
  const endMs = last.stoppedMs ?? parseMs(endedAt);
  if (endMs === null) return undefined;
  return Math.max(0, (endMs - first.anchorMs) / 1000);
}
