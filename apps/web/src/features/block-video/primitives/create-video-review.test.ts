import { createRoot, createSignal } from 'solid-js';
import { describe, expect, it } from 'vitest';
import type { VideoCommentStore } from '../context/video-comments';
import type { VideoCommentThread } from '../core/comments';
import { createVideoReview } from './create-video-review';

const thread = (
  id: string,
  timeMs: number | null,
  overrides: Partial<VideoCommentThread> = {}
): VideoCommentThread => ({
  id,
  anchor: timeMs === null ? null : { timeMs, region: null },
  resolved: false,
  author: { id: 'u1', name: 'Ada' },
  text: id,
  createdAt: 0,
  replyCount: 0,
  ...overrides,
});

const REGION = { x: 0.1, y: 0.2, width: 0.3, height: 0.4 };

/** The regions on the frame, with each one's opacity read now. */
const shownRegions = (review: ReturnType<typeof createVideoReview>) =>
  review.regions().map(({ opacity, ...shown }) => ({
    ...shown,
    opacity: opacity(),
  }));

/** A review over threads and a playhead the test moves by hand. */
function setup(initial: VideoCommentThread[], canComment = true) {
  const [threads, setThreads] = createSignal(initial);
  const [linked, setLinked] = createSignal<{ threadId: string }>();
  const [time, setTime] = createSignal(0);
  const [paused, setPaused] = createSignal(false);

  const store: VideoCommentStore = {
    threads,
    loading: () => false,
    failed: () => false,
    retry: () => {},
    canComment: () => canComment,
    setResolved: async () => {},
    Thread: () => null,
    Composer: () => null,
    linked,
  };
  const review = createVideoReview({
    store,
    playback: {
      time,
      duration: () => 100,
      seek: setTime,
      pause: () => setPaused(true),
    },
  });

  return { review, time, setTime, paused, setPaused, setLinked, setThreads };
}

/** Runs a test body under an owner, as a mounted view would. */
function inRoot(body: () => void | Promise<void>) {
  return createRoot(async (dispose) => {
    try {
      await body();
    } finally {
      dispose();
    }
  });
}

describe('createVideoReview', () => {
  it('opens a thread on a paused frame at its moment', () =>
    inRoot(() => {
      const { review, time, paused } = setup([thread('a', 42_000)]);
      const [first] = review.listed();
      if (!first) throw new Error('no thread');

      review.reveal(first);

      expect(review.openThread()).toBe('a');
      expect(time()).toBe(42);
      expect(paused()).toBe(true);
    }));

  it('tells the host when a thread is revealed and when the region tool is chosen', () =>
    inRoot(() => {
      const [threads] = createSignal([thread('a', 1000)]);
      const calls: string[] = [];
      const review = createVideoReview({
        store: {
          threads,
          loading: () => false,
          failed: () => false,
          retry: () => {},
          canComment: () => true,
          setResolved: async () => {},
          Thread: () => null,
          Composer: () => null,
        },
        playback: {
          time: () => 0,
          duration: () => 100,
          seek: () => {},
          pause: () => {},
        },
        onReveal: () => calls.push('reveal'),
        onArmRegion: () => calls.push('arm'),
      });
      const [first] = review.listed();
      if (!first) throw new Error('no thread');

      review.reveal(first);
      review.startRegion();

      expect(calls).toEqual(['reveal', 'arm']);
    }));

  it('opens a whole-video thread without moving playback', () =>
    inRoot(() => {
      const { review, time, paused } = setup([thread('whole', null)]);
      const [first] = review.listed();
      if (!first) throw new Error('no thread');

      review.reveal(first);

      expect(review.openThread()).toBe('whole');
      expect(time()).toBe(0);
      expect(paused()).toBe(false);
    }));

  it('switches to the list a revealed thread is in', () =>
    inRoot(() => {
      const resolved = thread('done', 5000, { resolved: true });
      const { review } = setup([thread('a', 1000), resolved]);
      expect(review.listed().map((t) => t.id)).toEqual(['a']);

      review.reveal(resolved);

      expect(review.filter()).toBe('resolved');
      expect(review.listed().map((t) => t.id)).toEqual(['done']);
    }));

  it('writes a comment at the playhead until it is set on the whole video', () =>
    inRoot(() => {
      const { review, setTime } = setup([]);
      setTime(12.3456);

      expect(review.draftAnchor()).toEqual({ timeMs: 12_346, region: null });

      review.setTimed(false);
      expect(review.draftAnchor()).toBeNull();
    }));

  it('keeps a drawn region on the frame it was drawn on', () =>
    inRoot(() => {
      const { review, setTime, paused } = setup([]);
      setTime(7);

      review.startRegion();
      expect(paused()).toBe(true);
      expect(review.drawing()).toBe(true);

      review.setRegion(REGION);
      expect(review.drawing()).toBe(false);
      expect(shownRegions(review)).toEqual([
        { threadId: undefined, region: REGION, open: true, opacity: 1 },
      ]);

      // Playback moved on: the comment still sits where the region was drawn.
      setTime(30);
      expect(review.draftAnchor()).toEqual({ timeMs: 7000, region: REGION });
      expect(review.regions()).toEqual([]);
    }));

  it('drops the region when the comment moves to the whole video', () =>
    inRoot(() => {
      const { review } = setup([]);
      review.setRegion(REGION);

      review.setTimed(false);
      review.setTimed(true);

      expect(review.draftRegion()).toBeNull();
    }));

  it('does not arm the region tool for a viewer who may not comment', () =>
    inRoot(() => {
      const { review, paused } = setup([], false);

      review.startRegion();

      expect(review.drawing()).toBe(false);
      expect(paused()).toBe(false);
    }));

  it('fades a region in before its moment and out after it, or holds it while its thread is open', () =>
    inRoot(() => {
      const withRegion = thread('a', 10_000);
      withRegion.anchor = { timeMs: 10_000, region: REGION };
      const { review, setTime } = setup([withRegion]);
      expect(review.regions()).toEqual([]);

      setTime(7.9);
      expect(review.regions()).toEqual([]);

      setTime(9);
      const fadingIn = review.regions();
      expect(shownRegions(review)).toEqual([
        { threadId: 'a', region: REGION, open: false, opacity: 0.5 },
      ]);

      setTime(10);
      expect(shownRegions(review)[0]?.opacity).toBe(1);

      setTime(11.5);
      expect(shownRegions(review)[0]?.opacity).toBe(0.25);
      // The box keeps its element through the fade.
      expect(review.regions()).toBe(fadingIn);

      setTime(12);
      expect(review.regions()).toEqual([]);

      setTime(60);
      review.toggleThread(withRegion);
      setTime(60);
      expect(shownRegions(review)).toEqual([
        { threadId: 'a', region: REGION, open: true, opacity: 1 },
      ]);
    }));

  it('holds the frame while writing at a moment, not on the whole video', () =>
    inRoot(() => {
      const { review, paused, setPaused } = setup([]);

      review.holdFrame();
      expect(paused()).toBe(true);

      setPaused(false);
      review.setTimed(false);
      review.holdFrame();
      expect(paused()).toBe(false);
    }));

  it('opens a posted thread in the open list and clears the draft', () =>
    inRoot(() => {
      const { review } = setup([thread('done', 0, { resolved: true })]);
      review.setFilter('resolved');
      review.setRegion(REGION);

      review.posted('new');

      expect(review.filter()).toBe('open');
      expect(review.openThread()).toBe('new');
      expect(review.draftRegion()).toBeNull();
    }));

  it('follows a comment link once its thread has loaded', () =>
    inRoot(async () => {
      const { review, time, setLinked, setThreads } = setup([]);

      setLinked({ threadId: 'late' });
      await Promise.resolve();
      expect(review.openThread()).toBeUndefined();

      setThreads([thread('late', 15_000)]);
      await Promise.resolve();
      expect(review.openThread()).toBe('late');
      expect(time()).toBe(15);
    }));

  it('keeps listing the same ids while the threads themselves are rebuilt', () =>
    inRoot(() => {
      const { review, setThreads } = setup([thread('a', 1000)]);
      const ids = review.listedIds();
      const regions = review.regions();

      // A reply arrived: every thread is a new object with the same id.
      setThreads([thread('a', 1000, { replyCount: 1 })]);

      expect(review.listedIds()).toBe(ids);
      expect(review.regions()).toBe(regions);
      expect(review.thread('a')?.replyCount).toBe(1);
    }));

  it('follows a comment link to its thread', () =>
    inRoot(async () => {
      const { review, time, setLinked } = setup([thread('a', 42_000)]);

      setLinked({ threadId: 'a' });
      await Promise.resolve();

      expect(review.openThread()).toBe('a');
      expect(time()).toBe(42);
    }));
});
