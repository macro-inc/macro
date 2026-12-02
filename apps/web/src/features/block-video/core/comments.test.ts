import { describe, expect, it } from 'vitest';
import {
  filterThreads,
  frameRect,
  inPlaybackOrder,
  isAtPlayhead,
  regionFromDrag,
  regionOpacity,
  timelineMarkers,
  type VideoCommentThread,
} from './comments';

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

describe('inPlaybackOrder', () => {
  it('lists moments in playback order, then whole-video comments by age', () => {
    const ordered = inPlaybackOrder([
      thread('whole-new', null, { createdAt: 20 }),
      thread('late', 9000),
      thread('whole-old', null, { createdAt: 10 }),
      thread('early', 1000),
      thread('early-second', 1000, { createdAt: 5 }),
    ]);

    expect(ordered.map((t) => t.id)).toEqual([
      'early',
      'early-second',
      'late',
      'whole-old',
      'whole-new',
    ]);
  });
});

describe('filterThreads', () => {
  it('separates open threads from resolved ones', () => {
    const threads = [thread('a', 0), thread('b', 0, { resolved: true })];

    expect(filterThreads(threads, 'open').map((t) => t.id)).toEqual(['a']);
    expect(filterThreads(threads, 'resolved').map((t) => t.id)).toEqual(['b']);
  });
});

describe('timelineMarkers', () => {
  it('places a mark per moment and leaves whole-video comments off', () => {
    const markers = timelineMarkers(
      [thread('a', 10_000), thread('b', 50_000), thread('whole', null)],
      100_000,
      0.02
    );

    expect(
      markers.map((m) => [m.position, m.threads.map((t) => t.id)])
    ).toEqual([
      [0.1, ['a']],
      [0.5, ['b']],
    ]);
  });

  it('groups threads too close to mark apart, seeking to the earliest', () => {
    const markers = timelineMarkers(
      [thread('b', 10_500), thread('a', 10_000), thread('c', 30_000)],
      100_000,
      0.02
    );

    expect(markers).toHaveLength(2);
    expect(markers[0]?.timeMs).toBe(10_000);
    expect(markers[0]?.threads.map((t) => t.id)).toEqual(['a', 'b']);
  });

  it('keeps a thread past the end on the timeline', () => {
    const [marker] = timelineMarkers([thread('a', 120_000)], 100_000, 0.02);

    expect(marker?.position).toBe(1);
  });

  it('has no marks before the duration is known', () => {
    expect(timelineMarkers([thread('a', 1000)], 0, 0.02)).toEqual([]);
    expect(timelineMarkers([thread('a', 1000)], Number.NaN, 0.02)).toEqual([]);
  });
});

describe('isAtPlayhead', () => {
  it('holds from the moment for a few seconds', () => {
    const at = thread('a', 10_000);

    expect(isAtPlayhead(at, 9999)).toBe(false);
    expect(isAtPlayhead(at, 10_000)).toBe(true);
    expect(isAtPlayhead(at, 12_999)).toBe(true);
    expect(isAtPlayhead(at, 13_000)).toBe(false);
    expect(isAtPlayhead(thread('whole', null), 0)).toBe(false);
  });
});

describe('regionOpacity', () => {
  it('fades in over the two seconds before the moment and out over the two after', () => {
    const at = thread('a', 10_000);

    expect(regionOpacity(at, 7000)).toBe(0);
    expect(regionOpacity(at, 8000)).toBe(0);
    expect(regionOpacity(at, 9000)).toBe(0.5);
    expect(regionOpacity(at, 10_000)).toBe(1);
    expect(regionOpacity(at, 11_500)).toBe(0.25);
    expect(regionOpacity(at, 12_000)).toBe(0);
    expect(regionOpacity(thread('whole', null), 0)).toBe(0);
  });
});

describe('frameRect', () => {
  it('letterboxes a wide frame in a tall stage', () => {
    expect(
      frameRect({ width: 400, height: 400 }, { width: 1920, height: 1080 })
    ).toEqual({ x: 0, y: 87.5, width: 400, height: 225 });
  });

  it('pillarboxes a tall frame in a wide stage', () => {
    expect(
      frameRect({ width: 800, height: 400 }, { width: 1080, height: 1920 })
    ).toEqual({ x: 287.5, y: 0, width: 225, height: 400 });
  });

  it('is unknown until both have a size', () => {
    expect(
      frameRect({ width: 0, height: 400 }, { width: 1920, height: 1080 })
    ).toBeUndefined();
    expect(
      frameRect({ width: 400, height: 400 }, { width: 0, height: 0 })
    ).toBeUndefined();
  });
});

describe('regionFromDrag', () => {
  const frame = { width: 1000, height: 500 };

  it('covers the dragged rectangle in fractions of the frame', () => {
    expect(
      regionFromDrag({ x: 100, y: 50 }, { x: 600, y: 300 }, frame)
    ).toEqual({ x: 0.1, y: 0.1, width: 0.5, height: 0.5 });
  });

  it('reads a drag up and to the left the same way', () => {
    expect(
      regionFromDrag({ x: 600, y: 300 }, { x: 100, y: 50 }, frame)
    ).toEqual({ x: 0.1, y: 0.1, width: 0.5, height: 0.5 });
  });

  it('stops at the edge of the frame', () => {
    expect(
      regionFromDrag({ x: 800, y: 400 }, { x: 1400, y: 900 }, frame)
    ).toEqual({ x: 0.8, y: 0.8, width: 0.2, height: 0.2 });
  });

  it('never rounds a region that reaches the edge past the frame', () => {
    // 4px into a 640px frame is 0.00625: rounding the edge and the size
    // separately would give 0.0063 + 0.9938.
    const region = regionFromDrag(
      { x: 4, y: 3 },
      { x: 900, y: 700 },
      { width: 640, height: 480 }
    );

    expect(region).toEqual({
      x: 0.0063,
      y: 0.0063,
      width: 0.9937,
      height: 0.9937,
    });
  });

  it('treats a click or a sliver as no region', () => {
    expect(regionFromDrag({ x: 100, y: 100 }, { x: 104, y: 300 }, frame)).toBe(
      null
    );
    expect(regionFromDrag({ x: 100, y: 100 }, { x: 100, y: 100 }, frame)).toBe(
      null
    );
  });
});
