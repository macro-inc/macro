import { UnsupportedGraphqlSoupError } from '@queries/soup/graphql/filter-ast';
import {
  firstPageRecord,
  recordedFirstPage,
} from '@queries/soup/graphql/first-page-golden';
import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest';
import { soupViewSoupInput } from './soup-view-input';
import {
  SOUP_VIEW_CASES_NOW,
  soupViewInputCases,
  unsupportedSoupViewInputCases,
} from './soup-view-input-cases.fixtures';

describe('soupViewSoupInput', () => {
  // Some presets filter by recency, so the cases compile at a fixed clock.
  beforeAll(() => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(SOUP_VIEW_CASES_NOW);
  });
  afterAll(() => vi.useRealTimers());

  it('sends the first page and input key every view tab sent before', () => {
    const cases = Object.entries(soupViewInputCases());
    expect(cases.length).toBeGreaterThan(200);
    for (const [name, options] of cases)
      expect(firstPageRecord(soupViewSoupInput(options)), name).toEqual(
        recordedFirstPage(name)
      );
  });

  it('refuses a grouped feed sort or mail view, as before', () => {
    const cases = Object.entries(unsupportedSoupViewInputCases());
    expect(cases.length).toBe(11);
    for (const [name, options] of cases)
      expect(() => soupViewSoupInput(options), name).toThrow(
        UnsupportedGraphqlSoupError
      );
  });
});
