import { SoupItemFieldsFragmentDoc } from '@service-storage/graphql/generated/graphql';
import {
  type GraphqlSoupInitialInput,
  type GraphqlSoupItem,
  getGraphqlSoupCacheHost,
  graphqlSoupProjectionSupported,
} from '@service-storage/graphql-soup';
import { type Accessor, createMemo } from 'solid-js';
import { arrayEquals } from '../../../core/util/compareUtils';
import { selectRecords } from '../../../graphql-cache/exchange/record-selection';
import { createPredicateQuery } from './create-predicate-query';
import { soupItemKey } from './reconciliation';

// Baseline rows carry a sort value only for rows whose membership the cache
// cannot decide, and those are never shown; any fixed value keeps the
// request the same for the same keys.
const UNUSED_SORT_TIMESTAMP = '1970-01-01T00:00:00.000Z';
const NO_ROWS: readonly GraphqlSoupItem[] = [];

/**
 * The rows inserted into one list (`feed-inserts.ts`), read live from the
 * device cache and kept only while the cache says they match the list's own
 * filters. A rename, a delete or a row leaving the list (marked done, outside
 * its facets) updates them like the list's other cached rows.
 *
 * The engine decides membership for each key as baseline evidence: a match
 * stays, a non-match (including a deleted record) goes, and a key whose facts
 * it cannot evaluate is not shown. Filters the engine cannot evaluate show no
 * inserts, and neither does a list with no cache host.
 */
export function createFeedInsertRows(options: {
  input: Accessor<GraphqlSoupInitialInput | undefined>;
  keys: Accessor<readonly string[]>;
}): Accessor<readonly GraphqlSoupItem[]> {
  const selection = selectRecords(SoupItemFieldsFragmentDoc);
  const live = createPredicateQuery<GraphqlSoupItem>({
    host: getGraphqlSoupCacheHost,
    query: () => {
      const keys = options.keys();
      const input = options.input();
      if (
        keys.length === 0 ||
        !input ||
        // A Mail view decides membership by its own message window.
        (input.emailView != null && input.emailView !== 'ALL') ||
        !graphqlSoupProjectionSupported() ||
        !getGraphqlSoupCacheHost()?.liveQueries
      )
        return;
      return {
        source: {
          filters: input.filters ?? {},
          // The feed's order is the server's; this only bounds the one
          // candidate the engine adds besides the baseline, which is dropped.
          sortMethod: 'UPDATED_AT',
          sortDirection: 'DESC',
          limit: 1,
          baseline: keys.map((key) => ({
            key,
            sortTimestamp: UNUSED_SORT_TIMESTAMP,
          })),
        },
        select: selection,
      };
    },
  });
  return createMemo(
    (previous: readonly GraphqlSoupItem[]) => {
      const keys = options.keys();
      const status = live.status();
      // A new key set registers a new view: keep the rows already shown
      // until it answers, instead of blinking them out.
      if (status === 'loading') {
        const wanted = new Set(keys);
        return previous.filter((record) => wanted.has(soupItemKey(record)));
      }
      const snapshot = live.data();
      if (status !== 'ready' || !snapshot) return NO_ROWS;
      const members = new Set(snapshot.keys);
      for (const key of snapshot.retainedKeys) members.delete(key);
      const records = new Map(
        snapshot.records.map((row) => [row.recordKey, row.record])
      );
      return keys.flatMap((key) => {
        const record = members.has(key) ? records.get(key) : undefined;
        return record ? [record] : [];
      });
    },
    NO_ROWS,
    { equals: arrayEquals }
  );
}
