import type { MessageData } from '@core/messages/types';
import type { CallRecordTranscriptSegment } from '@service-storage/generated/schemas/callRecordTranscriptSegment';
import { createMemo } from 'solid-js';
import { getSegmentVideoSeconds } from '../component/transcript-playback';
import { messageVideoSeconds } from '../core/recording-chat';
import type { RecordingGap } from '../core/recording-parts';

type TimelineRow =
  | {
      kind: 'transcript';
      key: string;
      seconds: number | null;
      segment: CallRecordTranscriptSegment;
    }
  | { kind: 'chat'; key: string; seconds: number; message: MessageData }
  | { kind: 'gap'; key: string; seconds: number; gap: RecordingGap };

/** Merge recorded speech and discussion into one stable playback timeline. */
export function createTranscriptTimeline(options: {
  transcript: CallRecordTranscriptSegment[];
  messages?: MessageData[];
  timelineStartMs: number | null;
  durationSeconds?: number;
  /** Where the recording was stopped and resumed: marked in the timeline. */
  gaps?: RecordingGap[];
}) {
  const timeline = createMemo<TimelineRow[]>(() => {
    const segments: TimelineRow[] = [...options.transcript]
      .sort((a, b) => a.sequenceNum - b.sequenceNum)
      .map((segment) => ({
        kind: 'transcript',
        key: segment.transcriptId,
        segment,
        seconds: getSegmentVideoSeconds(segment, options.timelineStartMs),
      }));
    const messages: TimelineRow[] = (options.messages ?? []).flatMap(
      (message) => {
        const seconds = messageVideoSeconds(
          message.created_at,
          options.timelineStartMs,
          options.durationSeconds
        );
        return seconds === null
          ? []
          : [{ kind: 'chat' as const, key: message.id, seconds, message }];
      }
    );
    const start = options.timelineStartMs;
    const gaps: TimelineRow[] =
      start === null
        ? []
        : (options.gaps ?? []).map((gap) => ({
            kind: 'gap' as const,
            key: `gap-${gap.fromMs}`,
            seconds: Math.max(0, (gap.fromMs - start) / 1000),
            gap,
          }));
    // A gap sorts before what starts at its own moment: everything in it
    // was said before the stop.
    return [...segments, ...messages, ...gaps].sort(
      (a, b) => (a.seconds ?? Infinity) - (b.seconds ?? Infinity)
    );
  });
  return timeline;
}
