import { createRoot } from 'solid-js';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import {
  columnLeftOf,
  createIdleReveal,
  createPageJump,
  nextScrollTrend,
  overflows,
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
  // A page 2000px tall in a 600px viewport: the bottom is at 1400.
  const page = { scrollHeight: 2000, clientHeight: 600 };

  function follow(positions: number[], start?: ScrollTrend) {
    let trend = start;
    const directions: string[] = [];
    for (const position of positions) {
      trend = nextScrollTrend(trend, { ...page, scrollTop: position });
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

  it('points down at the top and up at the bottom, and keeps that leaving them', () => {
    expect(follow([0, 5, 10], { direction: 'up', turn: 20 })).toEqual([
      'down',
      'down',
      'down',
    ]);
    expect(
      follow([1400, 1395, 1390], { direction: 'down', turn: 900 })
    ).toEqual(['up', 'up', 'up']);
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

describe('createPageJump', () => {
  let resizeCallbacks: (() => void)[] = [];

  // A page 2000px tall in a 600px viewport: the bottom is at 1400.
  function mountPage() {
    const element = document.createElement('div');
    let top = 0;
    let height = 2000;
    Object.defineProperties(element, {
      scrollHeight: { get: () => height },
      clientHeight: { value: 600 },
      scrollTop: {
        get: () => top,
        set: (value: number) => {
          top = value;
        },
      },
    });
    element.scrollTo = vi.fn();
    document.body.append(element);

    const { jump, dispose } = createRoot((dispose) => ({
      jump: createPageJump({ scroller: () => element, hideDelayMs: 3000 }),
      dispose,
    }));

    /** Moves through each position as one scroll event, noting the arrow after each. */
    function scrollThrough(positions: number[]) {
      return positions.map((position) => {
        top = position;
        element.dispatchEvent(new Event('scroll'));
        return jump.direction();
      });
    }
    function wheel() {
      element.dispatchEvent(new Event('wheel'));
    }
    /** Content grows or shrinks to `next` px without scrolling. */
    function resizeTo(next: number) {
      height = next;
      for (const callback of resizeCallbacks) callback();
    }

    return { element, jump, scrollThrough, wheel, resizeTo, dispose };
  }

  beforeEach(() => {
    vi.useFakeTimers();
    resizeCallbacks = [];
    vi.stubGlobal(
      'ResizeObserver',
      class {
        constructor(callback: () => void) {
          resizeCallbacks.push(callback);
        }
        observe() {}
        disconnect() {}
      }
    );
    vi.stubGlobal('matchMedia', () => ({ matches: false }));
  });

  afterEach(() => {
    vi.useRealTimers();
    vi.unstubAllGlobals();
    document.body.replaceChildren();
  });

  it('keeps pointing up through its own jump from the bottom to the top', () => {
    const page = mountPage();
    page.wheel();
    expect(page.scrollThrough([400, 900, 1400])).toEqual([
      'down',
      'down',
      'up',
    ]);

    page.jump.jump();
    expect(page.element.scrollTo).toHaveBeenCalledWith(
      expect.objectContaining({ top: 0 })
    );
    // The glide: up all the way, even when content above shifts it back down
    // 20px, then down once it has landed at the top.
    expect(page.scrollThrough([1396, 1390, 1380, 1000, 1020, 300, 0])).toEqual([
      'up',
      'up',
      'up',
      'up',
      'up',
      'up',
      'down',
    ]);
    page.dispose();
  });

  it('keeps the arrow it had at an edge as the reader scrolls away from it', () => {
    const page = mountPage();
    page.wheel();
    page.scrollThrough([400, 1400]);
    // Away from the bottom: still up.
    expect(page.scrollThrough([1395, 1388, 1300])).toEqual(['up', 'up', 'up']);
    // Up to the top, then away from it: still down.
    page.scrollThrough([600, 0]);
    expect(page.scrollThrough([5, 12, 100])).toEqual(['down', 'down', 'down']);
    page.dispose();
  });

  it('appears pointing the way the reader starts scrolling', () => {
    const page = mountPage();
    page.wheel();
    page.scrollThrough([400, 800]);
    vi.advanceTimersByTime(3000);
    expect(page.jump.visible()).toBe(false);

    // A fresh scroll up shows the button with the up arrow from its first move.
    page.wheel();
    expect(page.scrollThrough([795, 780, 700])).toEqual(['up', 'up', 'up']);
    // While it shows, a small move back still leaves the arrow alone.
    expect(page.scrollThrough([706])).toEqual(['up']);

    // A slow trackpad's half-pixel steps add up to the first move.
    vi.advanceTimersByTime(3000);
    page.wheel();
    expect(page.scrollThrough([706.5, 707, 707.5])).toEqual([
      'up',
      'up',
      'down',
    ]);
    page.dispose();
  });

  it('sets the arrow from the first move of a scroll key that brings it back', () => {
    const page = mountPage();
    page.wheel();
    page.scrollThrough([400, 800]);
    vi.advanceTimersByTime(3000);

    document.body.dispatchEvent(
      new KeyboardEvent('keydown', { key: 'PageUp', bubbles: true })
    );
    expect(page.scrollThrough([795])).toEqual(['up']);
    expect(page.jump.visible()).toBe(true);
    page.dispose();
  });

  it('aims a jump down again as content grows, and points up once it lands', () => {
    const page = mountPage();
    page.wheel();
    page.scrollThrough([400]);

    page.jump.jump();
    expect(page.scrollThrough([600, 900])).toEqual(['down', 'down']);
    page.resizeTo(2600);
    expect(page.element.scrollTo).toHaveBeenLastCalledWith(
      expect.objectContaining({ top: 2600 })
    );
    // Content shrinking above clamps the glide back a little: still down.
    expect(page.scrollThrough([1500, 1470, 2000])).toEqual([
      'down',
      'down',
      'up',
    ]);

    // More loads after it has landed: the arrow stays up and nothing re-aims.
    page.resizeTo(3000);
    expect(page.jump.direction()).toBe('up');
    expect(page.element.scrollTo).toHaveBeenCalledTimes(2);
    page.dispose();
  });

  it('lets go of a jump that stops short of the end', () => {
    const page = mountPage();
    page.wheel();
    page.scrollThrough([400]);

    page.jump.jump();
    page.scrollThrough([600]);
    // Something else scrolled the page and the glide ended mid-way.
    page.element.dispatchEvent(new Event('scrollend'));
    page.resizeTo(2600);
    expect(page.element.scrollTo).toHaveBeenCalledTimes(1);
    expect(page.scrollThrough([580])).toEqual(['up']);
    page.dispose();
  });
});
