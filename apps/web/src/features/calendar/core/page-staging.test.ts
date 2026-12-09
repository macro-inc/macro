import { simulate } from '@macro-inc/machine';
import { until } from '@solid-primitives/promise';
import { createRoot, createSignal } from 'solid-js';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { createPageStaging } from '../primitives/create-page-staging';
import { createVisiblePageLoad } from '../primitives/create-visible-page-load';
import {
  isPageInView,
  nextPageToBuild,
  PAGE_STAGING,
  type PageStagingState,
} from './page-staging';

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
});

const SEVEN_PAGES = [-3, -2, -1, 0, 1, 2, 3].map((position, key) => ({
  key,
  position,
}));

describe('PAGE_STAGING', () => {
  it('builds one page per idle moment, then stops', () => {
    const run = simulate(PAGE_STAGING, { t: 'staging', built: [] }, [
      { t: 'idle', next: 4 },
      { t: 'idle', next: 2 },
      { t: 'idle', next: undefined },
      { t: 'idle', next: 5 },
    ]);
    const states = run.steps.map((step) =>
      step.result === 'ignored' ? 'ignored' : step.result.state
    );
    expect(states).toEqual<(PageStagingState | 'ignored')[]>([
      { t: 'staging', built: [4] },
      { t: 'staging', built: [4, 2] },
      { t: 'staged', built: [4, 2] },
      'ignored',
    ]);
  });
});

describe('nextPageToBuild', () => {
  it('picks the nearest unbuilt page, the one ahead first', () => {
    const built = new Set([3]);
    const order: number[] = [];
    for (;;) {
      const next = nextPageToBuild(SEVEN_PAGES, 0, (key) => built.has(key));
      if (next === undefined) break;
      order.push(next);
      built.add(next);
    }
    expect(order).toEqual([4, 2, 5, 1, 6, 0]);
  });

  it('measures from where the viewport is, not from the first page', () => {
    // After paging two weeks ahead, slot 0 has been recycled to position 4.
    const pages = SEVEN_PAGES.map((page) =>
      page.key === 0 ? { ...page, position: 4 } : page
    );
    expect(nextPageToBuild(pages, 2, (key) => key === 5)).toBe(6);
  });
});

describe('isPageInView', () => {
  it('counts a neighbour once a swipe moves the viewport toward it', () => {
    expect(isPageInView(1, 0)).toBe(false);
    expect(isPageInView(1, 0.01)).toBe(true);
    expect(isPageInView(-1, 0.01)).toBe(false);
  });
});

describe('createPageStaging', () => {
  const snapPages = () =>
    SEVEN_PAGES.map(({ key, position }) => ({
      key,
      position: () => position,
      offset: () => position * 100,
    }));

  it('builds nothing while paused and nothing out of reach, without polling', () => {
    const callbacks: Array<() => void> = [];
    const schedule = (work: () => void) => {
      callbacks.push(work);
      return () => {
        const index = callbacks.indexOf(work);
        if (index !== -1) callbacks.splice(index, 1);
      };
    };
    const flushNext = () => callbacks.shift()?.();
    const [paused, setPaused] = createSignal(true);
    const [reach, setReach] = createSignal(1);
    const [viewport, setViewport] = createSignal(0);

    const { staging, dispose } = createRoot((dispose) => ({
      staging: createPageStaging({
        pages: snapPages,
        activePage: () => 3,
        viewport,
        moving: () => false,
        paused,
        reach,
        schedule,
      }),
      dispose,
    }));
    const built = () =>
      SEVEN_PAGES.filter((page) => staging.isBuilt(page.key)).map(
        (page) => page.position
      );

    expect(built()).toEqual([0]);
    expect(callbacks).toHaveLength(0);

    setPaused(false);
    flushNext();
    flushNext();
    expect(built()).toEqual([-1, 0, 1]);
    // The next page is two away: staging waits for the reach to grow.
    flushNext();
    expect(callbacks).toHaveLength(0);

    // A page swiped into view builds at once, out of reach or not.
    setViewport(1.2);
    expect(staging.isBuilt(5)).toBe(true);

    setReach(Number.POSITIVE_INFINITY);
    for (let step = 0; step < 10 && callbacks.length > 0; step++) flushNext();
    expect(built()).toEqual([-3, -2, -1, 0, 1, 2, 3]);
    dispose();
  });

  it('spaces off-screen builds after paint when requestIdleCallback is unavailable', async () => {
    vi.useFakeTimers();
    vi.stubGlobal('requestIdleCallback', undefined);
    vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) =>
      setTimeout(() => cb(performance.now()), 16)
    );
    vi.stubGlobal('cancelAnimationFrame', (id: number) => clearTimeout(id));

    await createRoot(async (dispose) => {
      const staging = createPageStaging({
        pages: snapPages,
        activePage: () => 3,
        viewport: () => 0,
        moving: () => false,
      });

      // After one animation frame (16ms), WebKit must not have built off-screen pages yet.
      await vi.advanceTimersByTimeAsync(20);
      expect(
        SEVEN_PAGES.filter((p) => staging.isBuilt(p.key)).map((p) => p.key)
      ).toEqual([3]);

      // After the post-paint fallback delay (16 + 180 = 196ms), exactly one neighbor builds.
      await vi.advanceTimersByTimeAsync(180);
      expect(
        SEVEN_PAGES.filter((p) => staging.isBuilt(p.key)).map((p) => p.position)
      ).toEqual([0, 1]);
      dispose();
    });
  });
});

describe('createVisiblePageLoad', () => {
  function visiblePage() {
    const [view, setView] = createSignal('week');
    const [loading, setLoading] = createSignal(true);
    const [fetching, setFetching] = createSignal(true);
    const active = {
      isLoading: loading,
      occurrencesQuery: {
        get isFetching() {
          return fetching();
        },
      },
    };
    const { loaded, dispose } = createRoot((dispose) => ({
      loaded: createVisiblePageLoad({ view, active: () => active }),
      dispose,
    }));
    const settle = () => {
      setLoading(false);
      setFetching(false);
    };
    return { loaded, dispose, setView, setFetching, settle };
  }

  it('counts the page loaded once it settles, and keeps it through refetches', async () => {
    const page = visiblePage();
    expect(page.loaded()).toBe(false);

    page.settle();
    await until(page.loaded);
    page.setFetching(true);
    expect(page.loaded()).toBe(true);
    page.dispose();
  });

  it('does not count a new view loaded from the state of the range it left', async () => {
    const page = visiblePage();
    page.settle();
    await until(page.loaded);

    // The page's query still shows the old range settled when the view
    // changes, and starts fetching the new one only after.
    page.setView('day');
    expect(page.loaded()).toBe(false);
    page.setFetching(true);
    await Promise.resolve();
    expect(page.loaded()).toBe(false);

    page.setFetching(false);
    await until(page.loaded);
    page.dispose();
  });
});
