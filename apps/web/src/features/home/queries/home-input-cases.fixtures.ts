import { HOME_TYPE_FILTER_GROUPS } from '../home-facets';
import type { HomeViewContext } from './home-query';

/** The clock the cases compile at: Signal's tab clause reads it. */
export const HOME_CASES_NOW = new Date('2026-11-29T08:00:00.000Z');

const VIEWER = 'macro|viewer@example.com';

const TYPE_IDS = HOME_TYPE_FILTER_GROUPS.flatMap((group) =>
  group.options.map((option) => option.id)
);

const FACETS: Record<string, HomeViewContext['facets']> = {
  none: {},
  unread: { read: ['unread'] },
  'read-and-unread': { read: ['read', 'unread'] },
  'one-type': { type: [TYPE_IDS[0]] },
  'every-type': { type: TYPE_IDS },
  'unread-two-types': { read: ['unread'], type: TYPE_IDS.slice(1, 3) },
  'unknown-type': { type: ['unknown'] },
};

/**
 * Home inputs over both tabs, every capability, with and without a viewer,
 * and with read and type facets, by case name.
 */
export function homeInputCases(): Record<string, HomeViewContext> {
  const cases: Record<string, HomeViewContext> = {};
  for (const tab of ['signal', 'noise'] as const)
    for (const foreignEntities of [false, true])
      for (const notifiedSort of [false, true])
        for (const userId of [VIEWER, undefined])
          for (const [facetName, facets] of Object.entries(FACETS))
            cases[
              [
                'home',
                tab,
                foreignEntities ? 'foreign' : 'no-foreign',
                notifiedSort ? 'notified' : 'updated',
                userId ? 'viewer' : 'no-user',
                facetName,
              ].join('.')
            ] = {
              tab,
              facets,
              facetContext: {},
              capabilities: { foreignEntities, notifiedSort },
              userId,
            };
  for (const id of TYPE_IDS)
    cases[`home.signal.type.${id}`] = {
      tab: 'signal',
      facets: { type: [id] },
      facetContext: {},
      capabilities: { foreignEntities: true, notifiedSort: true },
      userId: VIEWER,
    };
  return cases;
}
