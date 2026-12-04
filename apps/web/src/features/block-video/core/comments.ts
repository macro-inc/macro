/**
 * Comments on a video: a thread sits at a moment of playback, optionally on
 * a region of the frame shown then, or on the video as a whole. Pure helpers
 * for ordering, the timeline's markers, and frame geometry; the comments
 * themselves are written and shown by the comment store.
 */

/** A rectangle on the frame, in fractions of its width and height. */
export interface VideoRegion {
  x: number;
  y: number;
  width: number;
  height: number;
}

/** Where a thread sits in the video. */
export interface VideoCommentAnchor {
  /** Playback position, in milliseconds from the start. */
  timeMs: number;
  /** The part of that frame the thread is about; `null` for all of it. */
  region: VideoRegion | null;
}

export interface VideoPerson {
  id: string;
  name: string;
}

/** A thread as the player lists and marks it. */
export interface VideoCommentThread {
  /** The first comment's id. */
  id: string;
  /** `null` for a comment on the video as a whole. */
  anchor: VideoCommentAnchor | null;
  resolved: boolean;
  author: VideoPerson;
  /** The first comment as plain text, for previews. */
  text: string;
  /** Milliseconds since the epoch. */
  createdAt: number;
  replyCount: number;
}

export type CommentFilter = 'open' | 'resolved';

export interface Size {
  width: number;
  height: number;
}

export interface Point {
  x: number;
  y: number;
}

export interface Rect extends Point, Size {}

/** A stop on the timeline: the threads close enough to share one mark. */
export interface TimelineMarker {
  /** Where the mark sits, from 0 (start) to 1 (end). */
  position: number;
  /** The earliest thread's time, which a click seeks to. */
  timeMs: number;
  threads: VideoCommentThread[];
}

/** How long after its moment a thread counts as "at the playhead". */
export const PLAYHEAD_WINDOW_MS = 3000;

/** Smallest drag, as a fraction of the frame, that counts as a region. */
const MIN_REGION_FRACTION = 0.02;

export function filterThreads(
  threads: readonly VideoCommentThread[],
  filter: CommentFilter
): VideoCommentThread[] {
  return threads.filter((thread) =>
    filter === 'resolved' ? thread.resolved : !thread.resolved
  );
}

/**
 * Threads in the order the panel lists them: those at a moment in playback
 * order, then those on the whole video, oldest first.
 */
export function inPlaybackOrder(
  threads: readonly VideoCommentThread[]
): VideoCommentThread[] {
  const key = (thread: VideoCommentThread) =>
    thread.anchor?.timeMs ?? Number.POSITIVE_INFINITY;

  return [...threads].sort(
    (a, b) => key(a) - key(b) || a.createdAt - b.createdAt
  );
}

/**
 * The timeline's marks for threads at a moment. Threads closer together than
 * `minGap` (a fraction of the timeline) share one mark, so marks never
 * overlap however long the video is.
 */
export function timelineMarkers(
  threads: readonly VideoCommentThread[],
  durationMs: number,
  minGap: number
): TimelineMarker[] {
  if (!(durationMs > 0)) return [];

  const markers: TimelineMarker[] = [];
  for (const thread of inPlaybackOrder(threads)) {
    if (!thread.anchor) continue;

    const timeMs = Math.min(thread.anchor.timeMs, durationMs);
    const position = timeMs / durationMs;
    const last = markers.at(-1);
    if (last && position - last.position < minGap) {
      last.threads.push(thread);
      continue;
    }

    markers.push({ position, timeMs, threads: [thread] });
  }

  return markers;
}

/**
 * Whether playback is at a thread: from its moment until `PLAYHEAD_WINDOW_MS`
 * later, so a comment stays lit long enough to read while the video plays.
 */
export function isAtPlayhead(
  thread: VideoCommentThread,
  timeMs: number
): boolean {
  if (!thread.anchor) return false;

  const elapsed = timeMs - thread.anchor.timeMs;
  return elapsed >= 0 && elapsed < PLAYHEAD_WINDOW_MS;
}

/** How long a region takes to fade in before its moment, and out after it. */
export const REGION_FADE_MS = 2000;

/**
 * How visible a thread's region is with playback at `timeMs`: fully at its
 * moment, fading linearly to nothing `REGION_FADE_MS` before and after it.
 * 0 for a thread with no moment.
 */
export function regionOpacity(
  thread: VideoCommentThread,
  timeMs: number
): number {
  if (!thread.anchor) return 0;

  const distance = Math.abs(timeMs - thread.anchor.timeMs);
  return Math.max(0, 1 - distance / REGION_FADE_MS);
}

/**
 * Where the frame is drawn inside its stage: scaled to fit and centered, as
 * `object-fit: contain` draws it. `undefined` before either has a size.
 */
export function frameRect(stage: Size, video: Size): Rect | undefined {
  const sized = [stage.width, stage.height, video.width, video.height].every(
    (value) => value > 0
  );
  if (!sized) return undefined;

  const scale = Math.min(
    stage.width / video.width,
    stage.height / video.height
  );
  const width = video.width * scale;
  const height = video.height * scale;

  return {
    x: (stage.width - width) / 2,
    y: (stage.height - height) / 2,
    width,
    height,
  };
}

/** Regions are stored to this many steps across the frame. */
const REGION_STEPS = 10_000;

/** A position along the frame as a whole number of steps, inside the frame. */
const toSteps = (value: number, extent: number) =>
  Math.round(Math.max(0, Math.min(1, value / extent)) * REGION_STEPS);

/**
 * The region a drag between two points of the frame covers, in either
 * direction and clamped to the frame. `null` for a drag too small to be
 * meant as a region (a click).
 */
export function regionFromDrag(
  from: Point,
  to: Point,
  frame: Size
): VideoRegion | null {
  if (!(frame.width > 0 && frame.height > 0)) return null;

  // Edges are rounded as whole steps and the size taken between them, so a
  // region that reaches the frame's edge never rounds past it.
  const left = toSteps(Math.min(from.x, to.x), frame.width);
  const right = toSteps(Math.max(from.x, to.x), frame.width);
  const top = toSteps(Math.min(from.y, to.y), frame.height);
  const bottom = toSteps(Math.max(from.y, to.y), frame.height);

  const minimum = MIN_REGION_FRACTION * REGION_STEPS;
  if (right - left < minimum || bottom - top < minimum) return null;

  return {
    x: left / REGION_STEPS,
    y: top / REGION_STEPS,
    width: (right - left) / REGION_STEPS,
    height: (bottom - top) / REGION_STEPS,
  };
}
