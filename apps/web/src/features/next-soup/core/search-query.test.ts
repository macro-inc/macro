import type * as FeatureFlags from '@core/constant/featureFlags';
import { afterEach, describe, expect, it, vi } from 'vitest';

const flags = vi.hoisted(() => ({ calendarSearch: true }));

vi.mock('@core/constant/featureFlags', async (importOriginal) => ({
  ...(await importOriginal<typeof FeatureFlags>()),
  isCalendarSearchUiEnabled: () => flags.calendarSearch,
}));

import { compileGraphqlFilterTrees, NIL_UUID } from '../filters/filter-store';
import { createQueryStore } from '../filters/filter-store/query-store';
import { searchFiltersSchema } from './search-filters';
import { compileSearchQuery } from './search-query';

/** Whether a target's tree holds the NIL id outside a `not`, which shuts it;
 * an excluded NIL id leaves the target open. */
const pinned = (tree: unknown, negated = false): boolean => {
  if (!tree || typeof tree !== 'object') return false;
  const node = tree as { op?: string; operand?: unknown; expr?: unknown };
  if (node.op === 'not') return pinned(node.operand, !negated);
  if (node.op === 'leaf')
    return !negated && JSON.stringify(node.expr).includes(NIL_UUID);
  return Object.values(node).some((child) => pinned(child, negated));
};

/** The feed request the Search filter row sends for a type: it writes the
 * compiled filters through the view's query store. */
const filterRowFeed = (type: string, tags: unknown[] = []) => {
  const store = createQueryStore();
  store.replace(compileSearchQuery(searchFiltersSchema.parse({ type, tags })));
  return compileGraphqlFilterTrees(store.state);
};

describe('compileSearchQuery', () => {
  afterEach(() => {
    flags.calendarSearch = true;
  });

  it('lists calendar events, and only them, for the Calendar type', () => {
    const feed = filterRowFeed('calendar');
    expect(pinned(feed.calf)).toBe(false);
    for (const target of ['df', 'ef', 'cf', 'pf', 'chanf', 'callf'] as const)
      expect(pinned(feed[target])).toBe(true);
  });

  it('leaves calendar events out of other types and while calendar search is off', () => {
    expect(pinned(filterRowFeed('task').calf)).toBe(true);
    // The filter row has no tags for Calendar, so one kept from another
    // type doesn't apply, as for Channels.
    const tag = { propertyId: 'tags-1', type: 'select', value: 'finance-1' };
    expect(pinned(filterRowFeed('calendar', [tag]).calf)).toBe(false);
    flags.calendarSearch = false;
    expect(pinned(filterRowFeed('calendar').calf)).toBe(true);
  });
});
