import type { CallRecordTranscriptSegment } from '@service-storage/generated/schemas/callRecordTranscriptSegment';
import { describe, expect, it } from 'vitest';
import { formatCallTranscript } from './transcript-text';

const segment = (
  sequenceNum: number,
  startedAt: string,
  speakerId: string,
  content: string
): CallRecordTranscriptSegment => ({
  transcriptId: `t-${sequenceNum}`,
  sequenceNum,
  startedAt: `2026-07-27T${startedAt}Z`,
  speakerId,
  content,
});

const names: Record<string, string> = { a: 'Ada', b: 'Ben' };

describe('formatCallTranscript', () => {
  it('lists segments in spoken order, timed from the recording start', () => {
    const text = formatCallTranscript({
      title: 'Weekly sync',
      segments: [
        segment(2, '10:01:05', 'b', ' Sounds good. '),
        segment(1, '10:00:12', 'a', 'Hi all'),
        segment(3, '11:00:12', 'a', '   '),
      ],
      timelineStartMs: Date.parse('2026-07-27T10:00:00Z'),
      speakerName: (id) => names[id],
    });
    expect(text).toBe(
      'Weekly sync\n\n[0:12] Ada: Hi all\n\n[1:05] Ben: Sounds good.\n'
    );
  });

  it('leaves out times when the recording start is unknown', () => {
    const text = formatCallTranscript({
      title: 'Call',
      segments: [segment(1, '10:00:12', 'a', 'Hi')],
      timelineStartMs: null,
      speakerName: (id) => names[id],
    });
    expect(text).toBe('Call\n\nAda: Hi\n');
  });
});
