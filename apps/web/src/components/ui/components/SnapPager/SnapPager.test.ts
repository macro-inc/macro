import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { createSnapPager } from './SnapPager';

// A 1440px desktop window leaves the calendar pager this wide. CSS places
// page N at N times this width, while clientWidth rounds it to 1021.
const WIDTH = 1021.484375;

function fractionalViewport() {
  const viewport = document.createElement('div');
  Object.defineProperty(viewport, 'clientWidth', { value: Math.round(WIDTH) });
  viewport.getBoundingClientRect = () => new DOMRect(0, 0, WIDTH, 800);
  return viewport;
}

beforeEach(() => {
  vi.useFakeTimers();
  vi.stubGlobal('requestAnimationFrame', (callback: FrameRequestCallback) =>
    window.setTimeout(() => callback(performance.now()), 16)
  );
  vi.stubGlobal('cancelAnimationFrame', window.clearTimeout);
});

afterEach(() => {
  vi.useRealTimers();
  vi.restoreAllMocks();
  vi.unstubAllGlobals();
});
describe('SnapPager at a fractional viewport width', () => {
  it('scrolls to the offset where CSS lays out each page', () => {
    const viewport = fractionalViewport();
    const pager = createSnapPager();
    const detach = pager.attachViewport(viewport);
    try {
      expect(viewport.scrollLeft).toBeCloseTo(1000 * WIDTH, 3);
      pager.next();
      expect(pager.position()).toBe(1);
      expect(viewport.scrollLeft).toBeCloseTo(1001 * WIDTH, 3);
      pager.reset();
      expect(viewport.scrollLeft).toBeCloseTo(1000 * WIDTH, 3);
    } finally {
      detach();
    }
  });

  it('reads the page under a native scroll offset', () => {
    const viewport = fractionalViewport();
    const pager = createSnapPager();
    const detach = pager.attachViewport(viewport);
    try {
      viewport.scrollLeft = 1002 * WIDTH;
      viewport.dispatchEvent(new Event('scroll'));
      vi.advanceTimersByTime(16);
      expect(pager.position()).toBe(2);
      expect(pager.fractionalPosition()).toBeCloseTo(2, 6);
    } finally {
      detach();
    }
  });
});

describe('SnapPager wheel direction ownership', () => {
  it('waits for accumulated horizontal intent before paging, then still settles', () => {
    const viewport = fractionalViewport();
    const settled = vi.fn();
    const canceled = vi.fn();
    const pager = createSnapPager({
      onSettle: settled,
      onNavigationCancel: canceled,
    });
    const detach = pager.attachViewport(viewport);
    try {
      for (let index = 0; index < 3; index++) {
        viewport.dispatchEvent(
          new WheelEvent('wheel', { deltaX: 2, deltaY: 0.25, deltaMode: 0 })
        );
        vi.advanceTimersByTime(16);
        expect(pager.phase()).toBe('idle');
        expect(canceled).not.toHaveBeenCalled();
      }
      viewport.dispatchEvent(
        new WheelEvent('wheel', { deltaX: 2, deltaY: 0.25, deltaMode: 0 })
      );
      expect(pager.nativeScrolling()).toBe(true);
      viewport.scrollLeft = 1000.6 * WIDTH;
      viewport.dispatchEvent(new Event('scroll'));
      vi.advanceTimersByTime(400);
      expect(viewport.scrollLeft).toBeCloseTo(1001 * WIDTH, 3);
      expect(pager.phase()).toBe('idle');
      expect(settled).toHaveBeenCalledExactlyOnceWith(1);
    } finally {
      detach();
    }
  });

  it('ignores vertical drift before wheel dispatch and through a horizontal-looking momentum tail', () => {
    const viewport = fractionalViewport();
    const settled = vi.fn();
    const canceled = vi.fn();
    const pager = createSnapPager({
      onSettle: settled,
      onNavigationCancel: canceled,
    });
    const detach = pager.attachViewport(viewport);
    try {
      const origin = viewport.scrollLeft;
      viewport.scrollLeft = origin + 0.5;
      viewport.dispatchEvent(new Event('scroll'));
      for (const [deltaX, deltaY] of [
        [0.6, 0.2],
        [0.3, 3],
        [-0.2, 5],
        [3, 0.1],
      ]) {
        viewport.dispatchEvent(
          new WheelEvent('wheel', {
            deltaX,
            deltaY,
            deltaMode: 0,
            cancelable: true,
          })
        );
        viewport.scrollLeft += 0.5;
        viewport.dispatchEvent(new Event('scroll'));
        vi.advanceTimersByTime(16);
        expect(pager.phase()).toBe('idle');
        expect(pager.fractionalPosition()).toBe(0);
      }
      // The frame sampler must not acquire ownership from an event-free tail.
      viewport.scrollLeft += 20;
      vi.advanceTimersByTime(16);
      expect(pager.phase()).toBe('idle');
      expect(pager.fractionalPosition()).toBe(0);
      vi.advanceTimersByTime(400);
      expect(viewport.scrollLeft).toBeCloseTo(origin, 3);
      expect(settled).not.toHaveBeenCalled();
      expect(canceled).not.toHaveBeenCalled();
    } finally {
      detach();
    }
  });

  it.each([0, 1, 2])(
    'leaves vertical deltaMode %s scrolling native and keyboard navigation available',
    (deltaMode) => {
      const viewport = fractionalViewport();
      const pager = createSnapPager();
      const detach = pager.attachViewport(viewport);
      try {
        const event = new WheelEvent('wheel', {
          deltaX: 0.1,
          deltaY: 12,
          deltaMode,
          cancelable: true,
        });
        viewport.dispatchEvent(event);
        expect(event.defaultPrevented).toBe(false);
        expect(pager.phase()).toBe('idle');
        pager.next();
        vi.advanceTimersByTime(400);
        expect(pager.position()).toBe(1);
        expect(pager.phase()).toBe('idle');
      } finally {
        detach();
      }
    }
  );

  it('starts a new horizontal burst after vertical scrolling becomes quiet and supports shift-wheel', () => {
    const viewport = fractionalViewport();
    const pager = createSnapPager();
    const detach = pager.attachViewport(viewport);
    try {
      viewport.dispatchEvent(
        new WheelEvent('wheel', { deltaX: 1, deltaY: 12 })
      );
      vi.advanceTimersByTime(400);
      viewport.dispatchEvent(
        new WheelEvent('wheel', { deltaY: 1, deltaMode: 1, shiftKey: true })
      );
      expect(pager.nativeScrolling()).toBe(true);
      viewport.scrollLeft = 1000.6 * WIDTH;
      viewport.dispatchEvent(new Event('scroll'));
      vi.advanceTimersByTime(400);
      expect(pager.position()).toBe(1);
      expect(pager.phase()).toBe('idle');
    } finally {
      detach();
    }
  });

  it.each([false, true])(
    'releases vertical ownership after quiet for scroll-only input, with keyboard command %s',
    (command) => {
      const viewport = fractionalViewport();
      const pager = createSnapPager();
      const detach = pager.attachViewport(viewport);
      try {
        viewport.dispatchEvent(
          new WheelEvent('wheel', { deltaX: 0.2, deltaY: 12 })
        );
        if (command) pager.next();
        vi.advanceTimersByTime(400);
        const origin = viewport.scrollLeft;
        viewport.scrollLeft = origin + 6;
        viewport.dispatchEvent(new Event('scroll'));
        vi.advanceTimersByTime(16);
        expect(pager.phase()).toBe('idle');
        viewport.scrollLeft = origin + WIDTH;
        viewport.dispatchEvent(new Event('scroll'));
        vi.advanceTimersByTime(16);
        expect(pager.position()).toBe(command ? 2 : 1);
        expect(pager.nativeScrolling()).toBe(true);
        vi.advanceTimersByTime(400);
        expect(pager.phase()).toBe('idle');
      } finally {
        detach();
      }
    }
  );

  it('does not reuse a settled horizontal lock for scroll-before-wheel vertical noise', () => {
    const viewport = fractionalViewport();
    const settled = vi.fn();
    const pager = createSnapPager({ onSettle: settled });
    const detach = pager.attachViewport(viewport);
    try {
      viewport.dispatchEvent(new WheelEvent('wheel', { deltaX: 12 }));
      viewport.scrollLeft = 1001 * WIDTH;
      viewport.dispatchEvent(new Event('scroll'));
      vi.advanceTimersByTime(400);
      const origin = viewport.scrollLeft;
      viewport.scrollLeft += 0.5;
      viewport.dispatchEvent(new Event('scroll'));
      vi.advanceTimersByTime(16);
      expect(pager.phase()).toBe('idle');
      viewport.dispatchEvent(
        new WheelEvent('wheel', { deltaX: 0.2, deltaY: 12 })
      );
      vi.advanceTimersByTime(400);
      expect(viewport.scrollLeft).toBeCloseTo(origin, 3);
      expect(pager.position()).toBe(1);
      expect(settled).toHaveBeenCalledExactlyOnceWith(1);
    } finally {
      detach();
    }
  });
});
describe('SnapPager gesture settlement', () => {
  it('aligns a slow wheel release that proximity snapping leaves between pages', () => {
    const viewport = fractionalViewport();
    const settled = vi.fn();
    const pager = createSnapPager({ onSettle: settled });
    const detach = pager.attachViewport(viewport);
    try {
      viewport.dispatchEvent(new WheelEvent('wheel', { deltaX: 10 }));
      viewport.scrollLeft = 1000.46 * WIDTH;
      viewport.dispatchEvent(new Event('scroll'));
      vi.advanceTimersByTime(300);
      expect(viewport.scrollLeft).toBeCloseTo(1000.46 * WIDTH, 3);
      expect(pager.nativeScrolling()).toBe(true);
      vi.advanceTimersByTime(100);
      expect(viewport.scrollLeft).toBeCloseTo(1000 * WIDTH, 3);
      expect(pager.fractionalPosition()).toBe(0);
      expect(pager.phase()).toBe('idle');
      expect(pager.nativeScrolling()).toBe(false);
      expect(settled).toHaveBeenCalledExactlyOnceWith(0);
      vi.advanceTimersByTime(800);
      expect(settled).toHaveBeenCalledTimes(1);
    } finally {
      detach();
    }
  });

  it('samples a fast flick without a final scroll event before aligning', () => {
    const viewport = fractionalViewport();
    const pager = createSnapPager();
    const detach = pager.attachViewport(viewport);
    try {
      viewport.dispatchEvent(new WheelEvent('wheel', { deltaX: 240 }));
      viewport.scrollLeft = 1001.2 * WIDTH;
      viewport.dispatchEvent(new Event('scroll'));
      vi.advanceTimersByTime(200);
      viewport.scrollLeft = 1002.7 * WIDTH;
      vi.advanceTimersByTime(316);
      expect(pager.fractionalPosition()).toBeCloseTo(2.7, 6);
      expect(pager.nativeScrolling()).toBe(true);
      expect(viewport.scrollLeft).toBeCloseTo(1002.7 * WIDTH, 3);
      vi.advanceTimersByTime(100);
      expect(viewport.scrollLeft).toBeCloseTo(1003 * WIDTH, 3);
      expect(pager.position()).toBe(3);
      expect(pager.fractionalPosition()).toBe(3);
      expect(pager.phase()).toBe('idle');
    } finally {
      detach();
    }
  });

  it('also aligns late wheel momentum after an earlier quiet settlement', () => {
    const viewport = fractionalViewport();
    const pager = createSnapPager();
    const detach = pager.attachViewport(viewport);
    try {
      viewport.dispatchEvent(new WheelEvent('wheel', { deltaX: 10 }));
      viewport.scrollLeft = 1000.46 * WIDTH;
      viewport.dispatchEvent(new Event('scroll'));
      vi.advanceTimersByTime(400);
      expect(viewport.scrollLeft).toBeCloseTo(1000 * WIDTH, 3);
      viewport.scrollLeft = 1001.55 * WIDTH;
      viewport.dispatchEvent(new Event('scroll'));
      vi.advanceTimersByTime(400);
      expect(viewport.scrollLeft).toBeCloseTo(1002 * WIDTH, 3);
      expect(pager.position()).toBe(2);
      expect(pager.phase()).toBe('idle');
    } finally {
      detach();
    }
  });

  it('waits for a mouse drag to release before aligning its resting offset', () => {
    const viewport = fractionalViewport();
    const pager = createSnapPager();
    const detach = pager.attachViewport(viewport);
    try {
      const down = new Event('pointerdown');
      Object.defineProperty(down, 'pointerType', { value: 'mouse' });
      viewport.dispatchEvent(down);
      viewport.scrollLeft = 1000.6 * WIDTH;
      viewport.dispatchEvent(new Event('scroll'));
      vi.advanceTimersByTime(400);
      expect(viewport.scrollLeft).toBeCloseTo(1000.6 * WIDTH, 3);
      const up = new Event('pointerup');
      Object.defineProperty(up, 'pointerType', { value: 'mouse' });
      window.dispatchEvent(up);
      vi.advanceTimersByTime(400);
      expect(viewport.scrollLeft).toBeCloseTo(1001 * WIDTH, 3);
      expect(pager.phase()).toBe('idle');
    } finally {
      detach();
    }
  });

  it('returns to native touch snapping after a desktop wheel gesture', () => {
    const viewport = fractionalViewport();
    const pager = createSnapPager();
    const detach = pager.attachViewport(viewport);
    try {
      viewport.dispatchEvent(new WheelEvent('wheel', { deltaX: 10 }));
      viewport.scrollLeft = 1000.46 * WIDTH;
      viewport.dispatchEvent(new Event('scroll'));
      vi.advanceTimersByTime(400);
      expect(viewport.scrollLeft).toBeCloseTo(1000 * WIDTH, 3);
      viewport.dispatchEvent(new Event('touchstart'));
      viewport.scrollLeft = 1000.6 * WIDTH;
      viewport.dispatchEvent(new Event('scroll'));
      vi.advanceTimersByTime(400);
      expect(viewport.scrollLeft).toBeCloseTo(1000.6 * WIDTH, 3);
      window.dispatchEvent(new TouchEvent('touchend', { touches: [] }));
      vi.advanceTimersByTime(400);
      expect(viewport.scrollLeft).toBeCloseTo(1000.6 * WIDTH, 3);
      expect(pager.phase()).toBe('idle');
    } finally {
      detach();
    }
  });

  it('keeps a queued keyboard command authoritative over wheel alignment', () => {
    const viewport = fractionalViewport();
    viewport.scrollTo = vi.fn((options?: ScrollToOptions | number) => {
      if (typeof options === 'object')
        viewport.scrollLeft = options.left ?? viewport.scrollLeft;
    });
    const pager = createSnapPager();
    const detach = pager.attachViewport(viewport);
    try {
      viewport.dispatchEvent(new WheelEvent('wheel', { deltaX: 40 }));
      viewport.scrollLeft = 1000.6 * WIDTH;
      viewport.dispatchEvent(new Event('scroll'));
      pager.next();
      vi.advanceTimersByTime(1000);
      expect(viewport.scrollLeft).toBeCloseTo(1002 * WIDTH, 3);
      expect(pager.position()).toBe(2);
      expect(pager.phase()).toBe('idle');
    } finally {
      detach();
    }
  });
});
