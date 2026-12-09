import type { MachineDef } from '@macro-inc/machine';

/**
 * Which of the pager's off-screen pages have been built. The visible page is
 * built at once; the others follow one per idle moment, nearest first, so a
 * cold open never waits for grids nobody sees.
 */
export type PageStagingState =
  | { t: 'staging'; built: readonly number[] }
  | { t: 'staged'; built: readonly number[] };

/** The main thread was idle: build `next`, or finish when none is left. */
export type PageStagingEvent = { t: 'idle'; next: number | undefined };

export const PAGE_STAGING: MachineDef<PageStagingState, PageStagingEvent> = {
  staging: {
    on: (state, event) =>
      event.next === undefined
        ? { state: { t: 'staged', built: state.built } }
        : { state: { t: 'staging', built: [...state.built, event.next] } },
  },
  staged: { on: () => undefined },
};

export interface StagedPage {
  key: number;
  position: number;
}

/**
 * The unbuilt page nearest the viewport, the one ahead first: a reader
 * pages forward more often than back.
 */
export function nextPageToBuild(
  pages: readonly StagedPage[],
  viewport: number,
  isBuilt: (key: number) => boolean
): number | undefined {
  let next: StagedPage | undefined;
  for (const page of pages) {
    if (isBuilt(page.key)) continue;
    if (!next) {
      next = page;
      continue;
    }
    const distance = Math.abs(page.position - viewport);
    const best = Math.abs(next.position - viewport);
    if (distance < best || (distance === best && page.position > viewport))
      next = page;
  }
  return next?.key;
}

/** A page any part of which is on screen, as a swipe moves the viewport. */
export const isPageInView = (position: number, viewport: number) =>
  Math.abs(position - viewport) < 1;
