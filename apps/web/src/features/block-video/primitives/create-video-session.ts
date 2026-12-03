/**
 * One mounted video under review: the media element's playback state and the
 * review built on it. The element stays the owner of playback; everything
 * else reads it and asks it to move.
 */

import { createRecordingPlayback } from '@block-call/primitives/recording-playback';
import { createSignal } from 'solid-js';
import type { VideoCommentStore } from '../context/video-comments';
import { createVideoReview } from './create-video-review';

/** The length of one step back or forward, for videos of unknown rate. */
const FRAME_SECONDS = 1 / 30;

export function createVideoSession(
  store: VideoCommentStore,
  options: {
    /** A thread was opened from the timeline, the frame, or a link. */
    onReveal?: () => void;
  } = {}
) {
  const [video, setVideo] = createSignal<HTMLVideoElement>();
  // The player (frame and controls) goes full screen, not the frame alone.
  const [player, setPlayer] = createSignal<HTMLElement>();
  const playback = createRecordingPlayback(video, player);
  const pause = () => video()?.pause();

  const review = createVideoReview({
    store,
    playback: {
      time: playback.time,
      duration: playback.duration,
      seek: playback.seek,
      pause,
    },
    onReveal: options.onReveal,
    // Choosing the region tool hands the keyboard to the player, where the
    // drag happens and Escape cancels.
    onArmRegion: () => player()?.focus({ preventScroll: true }),
  });

  return {
    setVideo,
    player,
    setPlayer,
    playback,
    review,
    /** Holds on the frame one step back (-1) or forward (1). */
    stepFrame: (direction: -1 | 1) => {
      pause();
      // The element's own position: the reactive clock trails it between
      // media events while the video plays.
      const position = video()?.currentTime ?? playback.time();
      playback.seek(position + direction * FRAME_SECONDS);
    },
  };
}

export type VideoSession = ReturnType<typeof createVideoSession>;
