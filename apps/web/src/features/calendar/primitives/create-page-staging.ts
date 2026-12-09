import { createSolidMachine, solidScope } from '@macro-inc/machine/solid';
import { Telemetry, type TraceContext } from '@macro-inc/observability';
import type { SnapPage } from '@ui/components/SnapPager/SnapPager';
import { type Accessor, createEffect, createMemo, onCleanup } from 'solid-js';
import {
  isPageInView,
  nextPageToBuild,
  PAGE_STAGING,
  type PageStagingEvent,
  type PageStagingState,
} from '../core/page-staging';

/** Runs `work` later, once the main thread is free; returns its cancel. */
export type ScheduleIdle = (work: () => void) => () => void;

// A busy or hidden tab still builds its pages, a second late at most.
const IDLE_TIMEOUT_MS = 1000;
// Safari and the iOS app have no idle callback, and `scheduleIdle` from
// solid-primitives waits its whole timeout there: build a while after the next
// frame is painted instead, so a cold open never builds the hidden grids in
// consecutive frames.
const IDLE_FALLBACK_MS = 180;

const scheduleAfterIdle: ScheduleIdle = (work) => {
  if (typeof requestIdleCallback === 'function') {
    const handle = requestIdleCallback(work, { timeout: IDLE_TIMEOUT_MS });
    return () => cancelIdleCallback(handle);
  }
  let timer: ReturnType<typeof setTimeout> | undefined;
  const frame = requestAnimationFrame(() => {
    timer = setTimeout(work, IDLE_FALLBACK_MS);
  });
  return () => {
    cancelAnimationFrame(frame);
    if (timer !== undefined) clearTimeout(timer);
  };
};

export interface PageStagingOptions {
  pages: Accessor<readonly SnapPage[]>;
  activePage: Accessor<number>;
  /** The viewport's live position, fractional while a swipe moves it. */
  viewport: Accessor<number>;
  /** True while the pager moves: a page built then would stall the gesture. */
  moving: Accessor<boolean>;
  /** True while off-screen pages wait, such as for the visible page's data. */
  paused?: Accessor<boolean>;
  /** How many pages from the viewport off-screen builds go; all by default. */
  reach?: Accessor<number>;
  /** The trace each build joins: the view that opened the pager. */
  trace?: TraceContext;
  schedule?: ScheduleIdle;
}

/**
 * Builds the pager's visible page first and each other page when the main
 * thread is free and the pager is still, nearest first, while not `paused`
 * and within `reach`. A page that comes into view (paging, a swipe) is built
 * at once and stays built.
 */
export function createPageStaging(options: PageStagingOptions) {
  const schedule = options.schedule ?? scheduleAfterIdle;
  const shown = createMemo<readonly number[]>((previous) => {
    const viewport = options.viewport();
    const added = options
      .pages()
      .filter(
        (page) =>
          !previous.includes(page.key) &&
          (page.key === options.activePage() ||
            isPageInView(page.position(), viewport))
      )
      .map((page) => page.key);
    return added.length === 0 ? previous : [...previous, ...added];
  }, []);
  const machine = createSolidMachine<PageStagingState, PageStagingEvent>({
    initial: { t: 'staging', built: [] },
    def: PAGE_STAGING,
    scopes: {
      staging: solidScope((state, dispatch) => {
        createEffect(() => {
          if (options.paused?.()) return;
          const reach = options.reach?.() ?? Number.POSITIVE_INFINITY;
          // Settling on another page can bring an unbuilt one within reach.
          options.activePage();
          const build = () => {
            if (options.moving()) {
              cancel = schedule(build);
              return;
            }
            const viewport = options.viewport();
            const pages = options
              .pages()
              .map((page) => ({ key: page.key, position: page.position() }));
            const next = nextPageToBuild(
              pages,
              viewport,
              (key) => shown().includes(key) || state.built.includes(key)
            );
            const page = pages.find((candidate) => candidate.key === next);
            if (!page) {
              dispatch({ t: 'idle', next: undefined });
              return;
            }
            // The nearest unbuilt page is out of reach: wait for the reach or
            // the active page to change.
            if (Math.abs(page.position - viewport) > reach) return;
            const start = () =>
              Telemetry.span('calendar.page.build', {
                sampling: 'perf',
                attributes: {
                  'calendar.page.distance': Math.abs(page.position - viewport),
                  'calendar.page.built_count': state.built.length,
                },
              });
            const span = options.trace ? options.trace.run(start) : start();
            try {
              // The page mounts synchronously inside this dispatch.
              span.run(() => dispatch({ t: 'idle', next: page.key }));
            } finally {
              span.end();
            }
          };
          let cancel = schedule(build);
          onCleanup(() => cancel());
        });
      }),
    },
  });
  return {
    isBuilt: (key: number) =>
      shown().includes(key) || machine.state().built.includes(key),
    /** Built while on screen, so its loads are what the reader waits for. */
    isBuiltOnScreen: (key: number) => shown().includes(key),
  };
}
