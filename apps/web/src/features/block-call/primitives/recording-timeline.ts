import { fireAndForget } from '@core/util/fireAndForget';
import type { CallRecord } from '@service-call/client';
import { type Accessor, createMemo, type Signal } from 'solid-js';
import { createStore } from 'solid-js/store';
import {
  seekDedupeKey,
  shouldCoalesceSeekGenerationBump,
} from '../component/CallRecording/call-recording-utils';
import {
  getActiveTranscriptSequenceNum,
  getSegmentVideoSeconds,
  sortTranscriptSegments,
} from '../component/transcript-playback';
import {
  type PlayablePart,
  partAt,
  playableParts,
  secondsIntoPart,
} from '../core/recording-parts';

type RecordingTimelineState = {
  playbackSeconds: number;
  allowFutureLead: boolean;
  videoSeekGeneration: number;
};

/**
 * Coordinate media events, transcript seeks and the active transcript
 * segment. A recording its owner stopped and resumed plays one part at a time
 * in the one video: the timeline counts seconds from the first part's start,
 * so the transcript and chat keep one clock across parts, and a seek to a
 * moment in another part switches to it. A part that ends plays the next.
 */
export function createRecordingTimeline(
  record: Accessor<CallRecord>,
  videoRef: Accessor<HTMLVideoElement | undefined>,
  /** Which part plays, shared with what else follows it (Download). */
  [partPosition, setPartPosition]: Signal<number>
) {
  const [state, setState] = createStore<RecordingTimelineState>({
    playbackSeconds: 0,
    allowFutureLead: true,
    videoSeekGeneration: 0,
  });
  const sortedTranscript = createMemo(() =>
    sortTranscriptSegments(record().transcript)
  );

  let lastVideoSeekBumpKey: string | null = null;
  let lastVideoSeekBumpAtMs = 0;

  const parts = createMemo(() => playableParts(record()));
  const activePart = (): PlayablePart | undefined =>
    parts()[Math.min(partPosition(), parts().length - 1)];
  // Seconds to seek to once the next part's file has loaded.
  let pendingSeekSeconds: number | null = null;
  let playWhenLoaded = false;

  const timelineStartMs = createMemo(() => {
    const first = parts()[0];
    if (first) return first.anchorMs;
    const anchor = record().recordingStartedAt ?? record().startedAt;
    const ms = new Date(anchor).getTime();
    return Number.isFinite(ms) ? ms : null;
  });
  // Where the playing part's file starts on the timeline.
  const partOffsetSeconds = () => {
    const start = timelineStartMs();
    const part = activePart();
    if (start === null || !part) return 0;
    return (part.anchorMs - start) / 1000;
  };
  // A programmatic seek and its seeked event share one generation within 45ms.
  // Only seeks bump the generation used to restart transcript following.
  const bumpVideoSeekGeneration = (seconds: number) => {
    if (!Number.isFinite(seconds)) return;
    const key = seekDedupeKey(seconds);
    const now = performance.now();
    if (
      shouldCoalesceSeekGenerationBump(
        key,
        now,
        lastVideoSeekBumpKey,
        lastVideoSeekBumpAtMs
      )
    )
      return;
    lastVideoSeekBumpKey = key;
    lastVideoSeekBumpAtMs = now;
    setState('videoSeekGeneration', (n) => n + 1);
  };

  const activeSequenceNum = createMemo(() =>
    getActiveTranscriptSequenceNum(
      sortedTranscript(),
      state.playbackSeconds,
      timelineStartMs(),
      state.allowFutureLead
    )
  );

  const handleTimeUpdate = (
    seconds: number,
    source: 'playback' | 'seeking' | 'seeked'
  ) => {
    const timelineSeconds = seconds + partOffsetSeconds();
    setState({
      playbackSeconds: timelineSeconds,
      allowFutureLead: source === 'playback',
    });
    if (source === 'seeked') bumpVideoSeekGeneration(timelineSeconds);
  };

  /** Seek within the playing part's file, in its own seconds. */
  const seekInPart = (seconds: number) => {
    const video = videoRef();
    let maxTime = seconds;
    if (video && Number.isFinite(video.duration)) {
      maxTime = video.duration;
    }
    const targetSeconds = Math.max(0, Math.min(seconds, maxTime));
    const timelineSeconds = targetSeconds + partOffsetSeconds();
    setState({ playbackSeconds: timelineSeconds, allowFutureLead: false });
    bumpVideoSeekGeneration(timelineSeconds);
    if (video) video.currentTime = targetSeconds;
  };

  /** Play `position`'s part from `seconds` into its file, once it loads. */
  const switchPart = (position: number, seconds: number, play: boolean) => {
    const start = timelineStartMs();
    const part = parts()[position];
    if (!part) return;
    pendingSeekSeconds = seconds;
    playWhenLoaded = play;
    setPartPosition(position);
    const timelineSeconds =
      start === null ? seconds : seconds + (part.anchorMs - start) / 1000;
    setState({ playbackSeconds: timelineSeconds, allowFutureLead: false });
    bumpVideoSeekGeneration(timelineSeconds);
  };

  /** Seek to `seconds` on the timeline, in whichever part holds it. */
  const seekToSeconds = (seconds: number) => {
    if (!Number.isFinite(seconds)) return;
    const start = timelineStartMs();
    if (parts().length < 2 || start === null) {
      seekInPart(seconds);
      return;
    }
    const ms = start + Math.max(0, seconds) * 1000;
    const position = partAt(parts(), ms);
    const part = parts()[position];
    if (!part) return;
    const inPart = secondsIntoPart(part, ms);
    if (position === partPosition()) {
      seekInPart(inPart);
      return;
    }
    const video = videoRef();
    switchPart(position, inPart, !!video && !video.paused);
  };

  /** Pick a part to play from its start, from the part switcher. */
  const selectPart = (position: number) => {
    if (position === partPosition()) return;
    const video = videoRef();
    switchPart(position, 0, !!video && !video.paused);
  };

  /** The playing part's file loaded: apply a seek or play waiting on it. */
  const handlePartLoaded = () => {
    const video = videoRef();
    if (!video) return;
    if (pendingSeekSeconds !== null) {
      video.currentTime = pendingSeekSeconds;
      pendingSeekSeconds = null;
    }
    if (playWhenLoaded) {
      playWhenLoaded = false;
      fireAndForget(video.play(), 'call-recording');
    }
  };

  /** A part played to its end: go on with the next one. */
  const handleEnded = () => {
    const next = partPosition() + 1;
    if (next < parts().length) switchPart(next, 0, true);
  };

  const goToTranscriptSegment = (transcriptId: string) => {
    const segment = sortedTranscript().find(
      (s) => s.transcriptId === transcriptId
    );
    if (!segment) return;
    const seconds = getSegmentVideoSeconds(segment, timelineStartMs());
    if (seconds === null) return;
    seekToSeconds(seconds);
  };
  return {
    parts,
    activePart,
    partPosition,
    selectPart,
    handlePartLoaded,
    handleEnded,
    timelineStartMs,
    activeSequenceNum,
    handleTimeUpdate,
    seekToSeconds,
    goToTranscriptSegment,
    sortedTranscript,
    videoSeekGeneration: () => state.videoSeekGeneration,
  };
}
