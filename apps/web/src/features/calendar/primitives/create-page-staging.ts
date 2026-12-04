import { createSolidMachine } from '@macro-inc/machine/solid';
import { Telemetry } from '@macro-inc/observability';
import type { SnapPage } from '@ui/components/SnapPager/SnapPager';
import { type Accessor, createMemo } from 'solid-js';
import {
  isPageInView,
  nextPageToBuild,
  PAGE_STAGING,
  type PageStagingEvent,
  type PageStagingState,
} from '../core/page-staging';

/** Runs `work` once the main thread is free; returns its cancel. */
export type ScheduleIdle = (work: () => void) => () => void;

// A busy or hidden tab still builds its pages, a second late at most.
const IDLE_TIMEOUT_MS = 1000;

// Safari has no idle callback, and `scheduleIdle` from solid-primitives waits
// its whole timeout there: build after the next frame is painted instead.
const scheduleAfterIdle: ScheduleIdle = (work) => {
  if (typeof requestIdleCallback === 'function') {
    const handle = requestIdleCallback(work, { timeout: IDLE_TIMEOUT_MS });
    return () => cancelIdleCallback(handle);
  }
  let timer: ReturnType<typeof setTimeout> | undefined;
  const frame = requestAnimationFrame(() => {
    timer = setTimeout(work);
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
  schedule?: ScheduleIdle;
}

/**
 * Builds the pager's visible page first and each other page when the main
 * thread is free, nearest first. A page that comes into view (paging, a
 * swipe) is built at once and stays built.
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
      staging: (state, dispatch) =>
        schedule(() => {
          const viewport = options.viewport();
          const pages = options
            .pages()
            .map((page) => ({ key: page.key, position: page.position() }));
          const next = nextPageToBuild(pages, viewport, isBuilt);
          const page = pages.find((candidate) => candidate.key === next);
          if (!page) {
            dispatch({ t: 'idle', next: undefined });
            return;
          }
          const span = Telemetry.span('calendar.page.build', {
            sampling: 'perf',
            attributes: {
              'calendar.page.distance': Math.abs(page.position - viewport),
              'calendar.page.built_count': state.built.length,
            },
          });
          try {
            // The page mounts synchronously inside this dispatch.
            span.run(() => dispatch({ t: 'idle', next: page.key }));
          } finally {
            span.end();
          }
        }),
    },
  });
  const isBuilt = (key: number) =>
    shown().includes(key) || machine.state().built.includes(key);
  return {
    isBuilt,
    /** Built while on screen, so its loads are what the reader waits for. */
    isBuiltOnScreen: (key: number) => shown().includes(key),
  };
}
