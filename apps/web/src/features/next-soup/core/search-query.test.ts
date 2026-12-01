import type * as FeatureFlags from '@core/constant/featureFlags';
import { afterEach, describe, expect, it, vi } from 'vitest';

const flags = vi.hoisted(() => ({ calendarSearch: true }));

vi.mock('@core/constant/featureFlags', async (importOriginal) => ({
  ...(await importOriginal<typeof FeatureFlags>()),
  isCalendarSearchUiEnabled: () => flags.calendarSearch,
}));

import { compileToAst, NIL_UUID } from '../filters/filter-store';
import { createQueryStore } from '../filters/filter-store/query-store';
import { searchFiltersSchema } from './search-filters';
import { compileSearchQuery } from './search-query';

const EXCLUDED_NIL = new RegExp(
  `\\{"!":\\{"l":\\{"\\w+":"${NIL_UUID}"\\}\\}\\}`,
  'g'
);

/** A target the NIL id shuts; an excluded NIL id (`!id=NIL`) leaves it open. */
const pinned = (target: unknown) =>
  JSON.stringify(target ?? {})
    .replace(EXCLUDED_NIL, '')
    .includes(NIL_UUID);

/** The feed request the Search filter row sends for a type: it writes the
 * compiled filters through the view's query store. */
const filterRowFeed = (type: string, tags: unknown[] = []) => {
  const store = createQueryStore();
  store.replace(compileSearchQuery(searchFiltersSchema.parse({ type, tags })));
  return compileToAst(store.state);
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
