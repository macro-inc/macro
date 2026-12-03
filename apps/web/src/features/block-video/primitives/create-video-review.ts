/**
 * The review state of a video: which threads are listed, which is open, the
 * comment being written (at the playhead, on a region of a paused frame, or
 * on the whole video), and what the timeline and the frame mark as playback
 * moves. A followed comment link opens its thread at its moment.
 */

import { createEffect, createMemo, on } from 'solid-js';
import { createStore } from 'solid-js/store';
import type { VideoCommentStore } from '../context/video-comments';
import {
  type CommentFilter,
  filterThreads,
  inPlaybackOrder,
  isAtPlayhead,
  regionOpacity,
  timelineMarkers,
  type VideoCommentAnchor,
  type VideoCommentThread,
  type VideoRegion,
} from '../core/comments';

/** What the review needs of playback: where it is, and how to move it. */
export interface VideoReviewPlayback {
  /** Seconds from the start. */
  time: () => number;
  /** Seconds; 0 until the video's length is known. */
  duration: () => number;
  seek: (seconds: number) => void;
  pause: () => void;
}

/** A region drawn on a paused frame, with the frame it was drawn on. */
interface DraftRegion {
  timeMs: number;
  region: VideoRegion;
}

interface ReviewState {
  filter: CommentFilter;
  openThread: string | undefined;
  /** Whether the comment being written sits at a moment. */
  timed: boolean;
  region: DraftRegion | null;
  /** The next drag on the frame draws a region. */
  drawing: boolean;
}

/** A region shown on the frame, for a thread or the comment being written. */
export interface ShownRegion {
  /** `undefined` for the comment being written. */
  threadId: string | undefined;
  region: VideoRegion;
  open: boolean;
  /**
   * From 0 to 1, read as playback moves: a region fades in before its
   * thread's moment and out after it; an open thread's or the draft's is 1.
   */
  opacity: () => number;
}

const sameIds = (a: readonly string[], b: readonly string[]) =>
  a.length === b.length && a.every((id, index) => id === b[index]);

/** Marks closer than this fraction of the timeline share one mark. */
const MARKER_MIN_GAP = 0.012;

/** Playback this close to a frame still shows it, for a region drawn there. */
const SAME_FRAME_MS = 50;

export function createVideoReview(options: {
  store: VideoCommentStore;
  playback: VideoReviewPlayback;
  /** A thread was shown at its moment; the host brings its list into view. */
  onReveal?: () => void;
  /** The region tool was chosen; the host readies the frame for the drag. */
  onArmRegion?: () => void;
}) {
  const { store, playback } = options;
  const [state, setState] = createStore<ReviewState>({
    filter: 'open',
    openThread: undefined,
    timed: true,
    region: null,
    drawing: false,
  });

  const timeMs = () => Math.round(playback.time() * 1000);

  /** Threads for the panel: the filter's, in playback order. */
  const listed = createMemo(() =>
    inPlaybackOrder(filterThreads(store.threads(), state.filter))
  );

  // The store hands out new thread objects whenever any comment changes.
  // Lists render by id, which stays the same, so a card with a reply being
  // written is never rebuilt under its writer.
  const listedIds = createMemo(() => listed().map((thread) => thread.id), [], {
    equals: sameIds,
  });

  const byId = createMemo(
    () => new Map(store.threads().map((thread) => [thread.id, thread]))
  );

  const markers = createMemo(() =>
    timelineMarkers(listed(), playback.duration() * 1000, MARKER_MIN_GAP)
  );

  // Which threads show their region changes only as playback enters or
  // leaves a comment's fade, not on every tick, so the boxes on the frame keep
  // their elements (and a press on one lasts until it is released). Their
  // opacity is read separately, as playback moves.
  const regionThreadIds = createMemo(
    () => {
      const now = timeMs();
      return listed()
        .filter((thread) => {
          if (!thread.anchor?.region) return false;
          return (
            thread.id === state.openThread || regionOpacity(thread, now) > 0
          );
        })
        .map((thread) => thread.id);
    },
    [],
    { equals: sameIds }
  );

  const draftRegionShown = createMemo(() => {
    const draft = state.region;
    return !!draft && Math.abs(timeMs() - draft.timeMs) <= SAME_FRAME_MS;
  });

  const regions = createMemo((): ShownRegion[] => {
    const shown: ShownRegion[] = [];

    for (const threadId of regionThreadIds()) {
      const region = byId().get(threadId)?.anchor?.region;
      if (!region) continue;

      const open = threadId === state.openThread;
      shown.push({
        threadId,
        region,
        open,
        opacity: () => {
          if (open) return 1;
          const thread = byId().get(threadId);
          return thread ? regionOpacity(thread, timeMs()) : 0;
        },
      });
    }

    const draft = state.region;
    if (draft && draftRegionShown()) {
      shown.push({
        threadId: undefined,
        region: draft.region,
        open: true,
        opacity: () => 1,
      });
    }

    return shown;
  });

  /** Shows a thread: its list, its moment on a paused frame, and it open. */
  const reveal = (thread: VideoCommentThread) => {
    setState({
      filter: thread.resolved ? 'resolved' : 'open',
      openThread: thread.id,
    });
    options.onReveal?.();
    if (!thread.anchor) return;

    playback.pause();
    playback.seek(thread.anchor.timeMs / 1000);
  };

  // A followed link waits for its thread: a long discussion loads in pages,
  // and a comment that has just arrived is not in a cached list yet.
  const followed = createMemo(() => {
    const link = store.linked?.();
    return link && byId().has(link.threadId) ? link : undefined;
  });

  // Following a comment link (navigation, an external event) shows its
  // thread at its moment.
  createEffect(
    on(followed, (link) => {
      const thread = link && byId().get(link.threadId);
      if (thread) reveal(thread);
    })
  );

  return {
    store,
    filter: () => state.filter,
    setFilter: (filter: CommentFilter) =>
      setState({ filter, openThread: undefined }),
    countOf: (filter: CommentFilter) =>
      filterThreads(store.threads(), filter).length,
    listed,
    listedIds,
    /** The thread with this id, as it is now. */
    thread: (threadId: string) => byId().get(threadId),
    markers,
    regions,
    openThread: () => state.openThread,
    isAtPlayhead: (thread: VideoCommentThread) =>
      isAtPlayhead(thread, timeMs()),
    reveal,
    /** Opens a thread at its moment, or closes it when it is the open one. */
    toggleThread: (thread: VideoCommentThread) => {
      if (state.openThread === thread.id) setState('openThread', undefined);
      else reveal(thread);
    },

    /** Whether the comment being written sits at a moment. */
    timed: () => state.timed,
    /** A comment on the whole video carries no moment and no region. */
    setTimed: (timed: boolean) =>
      setState({
        timed,
        region: timed ? state.region : null,
        drawing: timed && state.drawing,
      }),
    /** The moment the comment being written sits at, in milliseconds. */
    draftTimeMs: () => state.region?.timeMs ?? timeMs(),
    draftRegion: () => state.region?.region ?? null,
    drawing: () => state.drawing,
    /** Holds the frame and lets the next drag on it draw a region. */
    startRegion: () => {
      if (!store.canComment()) return;

      playback.pause();
      setState({ drawing: true, timed: true });
      options.onArmRegion?.();
    },
    cancelRegion: () => setState({ drawing: false, region: null }),
    /** A region was drawn on the frame playback is paused at. */
    setRegion: (region: VideoRegion) =>
      setState({
        region: { timeMs: timeMs(), region },
        drawing: false,
        timed: true,
      }),
    /** Where the comment being written sits; `null` for the whole video. */
    draftAnchor: (): VideoCommentAnchor | null => {
      if (!state.timed) return null;
      if (state.region) return { ...state.region };

      return { timeMs: timeMs(), region: null };
    },
    /** The person began writing: a comment at a moment holds its frame. */
    holdFrame: () => {
      if (state.timed) playback.pause();
    },
    /** The comment was posted: its thread opens in the open list. */
    posted: (threadId: string) =>
      setState({
        filter: 'open',
        openThread: threadId,
        region: null,
        drawing: false,
      }),
  };
}

export type VideoReview = ReturnType<typeof createVideoReview>;
