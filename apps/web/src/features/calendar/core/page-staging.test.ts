import { simulate } from '@macro-inc/machine';
import { describe, expect, it } from 'vitest';
import {
  isPageInView,
  nextPageToBuild,
  PAGE_STAGING,
  type PageStagingState,
} from './page-staging';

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
