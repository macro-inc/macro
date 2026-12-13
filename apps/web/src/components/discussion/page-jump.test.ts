import { createRoot } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  columnLeftOf,
  createIdleReveal,
  nextScrollTrend,
  overflows,
  pageJumpDirection,
  type ScrollTrend,
} from './page-jump';

describe('overflows', () => {
  it('is false when the page fits, even with a fractional remainder', () => {
    expect(
      overflows({ scrollTop: 0, scrollHeight: 600, clientHeight: 600 })
    ).toBe(false);
    expect(
      overflows({ scrollTop: 0, scrollHeight: 600.5, clientHeight: 600 })
    ).toBe(false);
    expect(
      overflows({ scrollTop: 0, scrollHeight: 2000, clientHeight: 600 })
    ).toBe(true);
  });
});

describe('nextScrollTrend', () => {
  function follow(positions: number[]) {
    let trend: ScrollTrend | undefined;
    const directions: string[] = [];
    for (const position of positions) {
      trend = nextScrollTrend(trend, position);
      directions.push(trend.direction);
    }
    return directions;
  }

  it('starts down and follows the reader up and back down', () => {
    expect(follow([0, 200, 400, 300, 100, 500])).toEqual([
      'down',
      'down',
      'down',
      'up',
      'up',
      'down',
    ]);
  });

  it('ignores moves back of 12px or less, measured from the furthest point', () => {
    // Down to 400, then back 12px in two steps: still down.
    expect(follow([0, 400, 394, 388])).toEqual([
      'down',
      'down',
      'down',
      'down',
    ]);
    // One more pixel back turns it up.
    expect(follow([0, 400, 394, 387])).toEqual(['down', 'down', 'down', 'up']);
  });

  it('measures the flip back down from the highest point reached going up', () => {
    expect(follow([0, 400, 300, 200, 210, 213])).toEqual([
      'down',
      'down',
      'up',
      'up',
      'up',
      'down',
    ]);
  });
});

describe('pageJumpDirection', () => {
  const page = { scrollHeight: 2000, clientHeight: 600 };

  it('follows the trend between the ends', () => {
    expect(
      pageJumpDirection(
        { direction: 'up', turn: 700 },
        { ...page, scrollTop: 700 }
      )
    ).toBe('up');
  });

  it('never points the way that would do nothing', () => {
    // After a jump up lands at the top, and after a jump down lands at the bottom.
    expect(
      pageJumpDirection({ direction: 'up', turn: 0 }, { ...page, scrollTop: 0 })
    ).toBe('down');
    expect(
      pageJumpDirection(
        { direction: 'down', turn: 1400 },
        { ...page, scrollTop: 1400 }
      )
    ).toBe('up');
  });
});

describe('columnLeftOf', () => {
  it('sits 16px left of the column', () => {
    expect(
      columnLeftOf({
        pane: { left: 100 },
        column: { left: 500 },
        buttonWidth: 36,
      })
    ).toEqual({ left: 348, beside: true });
  });

  it('holds 16px inside the pane when the column leaves no room', () => {
    expect(
      columnLeftOf({
        pane: { left: 100 },
        column: { left: 120 },
        buttonWidth: 36,
      })
    ).toEqual({ left: 16, beside: false });
  });
});

describe('createIdleReveal', () => {
  beforeEach(() => {
    vi.useFakeTimers();
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  it('is hidden at rest and shows until the delay after the last scroll', () => {
    createRoot((dispose) => {
      const reveal = createIdleReveal(3000);
      expect(reveal.shown()).toBe(false);

      reveal.reveal();
      vi.advanceTimersByTime(2000);
      reveal.reveal();
      vi.advanceTimersByTime(2999);
      expect(reveal.shown()).toBe(true);

      vi.advanceTimersByTime(1);
      expect(reveal.shown()).toBe(false);
      dispose();
    });
  });

  it('stays while any hold remains, then waits the delay after the last', () => {
    createRoot((dispose) => {
      const reveal = createIdleReveal(3000);
      reveal.hold('near', true);
      reveal.hold('hover', true);
      reveal.hold('focus', true);
      vi.advanceTimersByTime(10_000);
      expect(reveal.shown()).toBe(true);

      reveal.hold('hover', false);
      reveal.hold('near', false);
      vi.advanceTimersByTime(10_000);
      expect(reveal.shown()).toBe(true);

      reveal.hold('focus', false);
      vi.advanceTimersByTime(2999);
      expect(reveal.shown()).toBe(true);
      vi.advanceTimersByTime(1);
      expect(reveal.shown()).toBe(false);
      dispose();
    });
  });

  it('does not restart the delay for a hold that was never taken', () => {
    createRoot((dispose) => {
      const reveal = createIdleReveal(3000);
      reveal.hold('near', false);
      expect(reveal.shown()).toBe(false);
      dispose();
    });
  });

  it('forgets its holds on release, leaving only the scroll delay', () => {
    createRoot((dispose) => {
      const reveal = createIdleReveal(3000);
      reveal.hold('hover', true);
      reveal.hold('focus', true);
      reveal.release();
      expect(reveal.shown()).toBe(false);
      dispose();
    });
  });
});
