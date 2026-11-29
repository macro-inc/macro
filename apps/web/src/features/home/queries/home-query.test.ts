import { makeGraphqlSoupInput } from '@queries/soup/graphql/ast';
import fc from 'fast-check';
import { describe, expect, it } from 'vitest';
import { HOME_TYPE_FILTER_GROUPS } from '../home-facets';
import {
  buildHomeQuery,
  buildHomeSoupInput,
  type HomeViewContext,
} from './home-query';

const RUNS = Number(process.env.SOUP_FILTER_RUNS ?? 300);
const SEED = Number(process.env.SOUP_FILTER_SEED ?? 20_261_129);

const TYPE_IDS = HOME_TYPE_FILTER_GROUPS.flatMap((group) =>
  group.options.map((option) => option.id)
);

const contexts: fc.Arbitrary<HomeViewContext> = fc.record({
  tab: fc.constantFrom('signal' as const, 'noise' as const),
  facets: fc.record(
    {
      read: fc.subarray(['unread', 'read', 'unknown']),
      type: fc.subarray([...TYPE_IDS, 'none', 'unknown']),
    },
    { requiredKeys: [] }
  ),
  facetContext: fc.constant({}),
  capabilities: fc.record({
    foreignEntities: fc.boolean(),
    notifiedSort: fc.boolean(),
  }),
  userId: fc.constantFrom(undefined, 'macro|viewer@example.com'),
});

describe('buildHomeSoupInput', () => {
  it('equals the REST translation of the Home query', () => {
    const now = new Date('2026-11-29T08:00:00.000Z');
    fc.assert(
      fc.property(contexts, (context) => {
        expect(JSON.stringify(buildHomeSoupInput(context, { now }))).toBe(
          JSON.stringify(makeGraphqlSoupInput(buildHomeQuery(context, { now })))
        );
      }),
      { numRuns: RUNS, seed: SEED }
    );
  });

  it('sorts by notification only when the caller allows it', () => {
    const context: HomeViewContext = {
      tab: 'signal',
      facets: {},
      facetContext: {},
      capabilities: { foreignEntities: true, notifiedSort: true },
      userId: 'macro|viewer@example.com',
    };
    expect(buildHomeSoupInput(context).initial.sortMethod).toBe('NOTIFIED_AT');
    expect(
      buildHomeSoupInput({
        ...context,
        capabilities: { ...context.capabilities, notifiedSort: false },
      }).initial.sortMethod
    ).toBe('UPDATED_AT');
  });
});
