import { formatVideoTimestamp } from '@core/util/duration';
import type { CallRecordTranscriptSegment } from '@service-storage/generated/schemas/callRecordTranscriptSegment';

/**
 * A call's transcript as plain text: the title, then one paragraph per
 * segment in spoken order, `[m:ss] Speaker: words`, timed from the
 * recording's start as the transcript view shows it (no time when the start
 * is unknown). Spoken order is start time, as the view orders them: sequence
 * numbers don't always follow it.
 */
export function formatCallTranscript(options: {
  title: string;
  segments: CallRecordTranscriptSegment[];
  timelineStartMs: number | null;
  speakerName: (speakerId: string) => string;
}): string {
  const rows = [...options.segments]
    .sort(
      (a, b) => spokenAtMs(a) - spokenAtMs(b) || a.sequenceNum - b.sequenceNum
    )
    .filter((segment) => segment.content.trim() !== '')
    .map((segment) => {
      const time = segmentTime(segment, options.timelineStartMs);
      const prefix = time === null ? '' : `[${time}] `;
      return `${prefix}${options.speakerName(segment.speakerId)}: ${segment.content.trim()}`;
    });
  return `${[options.title, ...rows].join('\n\n')}\n`;
}

/** When a segment was spoken; segments without a time sort last. */
function spokenAtMs(segment: CallRecordTranscriptSegment): number {
  const ms = Date.parse(segment.startedAt);
  return Number.isFinite(ms) ? ms : Number.POSITIVE_INFINITY;
}

function segmentTime(
  segment: CallRecordTranscriptSegment,
  timelineStartMs: number | null
): string | null {
  if (timelineStartMs === null) return null;
  const startedMs = Date.parse(segment.startedAt);
  if (!Number.isFinite(startedMs)) return null;
  return formatVideoTimestamp((startedMs - timelineStartMs) / 1000);
}
