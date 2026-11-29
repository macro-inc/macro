import {
  type GraphqlEntityFilterAst,
  SoupItemFieldsFragmentDoc,
} from '@service-storage/graphql/generated/graphql';
import {
  type GraphqlSoupInitialInput,
  type GraphqlSoupItem,
  getGraphqlSoupCacheHost,
} from '@service-storage/graphql-soup';
import { graphqlSoupProjectionSupported } from '@service-storage/graphql-soup-transport';
import { ResultAsync } from 'neverthrow';
import { type Accessor, createMemo, mapArray, untrack } from 'solid-js';
import { arrayEquals } from '../../../core/util/compareUtils';
import {
  type RecordSelection,
  selectRecords,
} from '../../../graphql-cache/exchange/record-selection';
import type { CacheHost } from '../../../graphql-cache/host/types';
import type { GraphqlSoupInsertAnswer } from './active-queries';
import { createPredicateQuery } from './create-predicate-query';
import { soupFiltersForKind } from './entity-input';
import { soupItemKey } from './reconciliation';

// Baseline rows carry a sort value only for rows whose membership the cache
// cannot decide, and those are never shown; any fixed value keeps the
// request the same for the same keys.
const UNUSED_SORT_TIMESTAMP = '1970-01-01T00:00:00.000Z';
const NO_ROWS: readonly GraphqlSoupItem[] = [];
// Distinct list filters a session asks the cache about, per host.
const MAX_EVALUATIONS = 64;
const EVALUATIONS = new WeakMap<
  object,
  Map<string, Promise<GraphqlSoupInsertAnswer>>
>();

export type FeedInsertRows = {
  /** The inserted rows the list shows, in insert order. */
  rows: Accessor<readonly GraphqlSoupItem[]>;
  /** Whether the list can show an inserted row with this key at all. */
  takes: (key: string) => Promise<GraphqlSoupInsertAnswer>;
};

const keyTypename = (key: string) => key.slice(0, key.indexOf(':'));

/** The list's filters for rows of one kind, where the cache could show one. */
function feedInsertFilters(
  input: GraphqlSoupInitialInput | undefined,
  typename: string
): GraphqlEntityFilterAst | undefined {
  if (!input) return undefined;
  // A Mail view decides its threads by its own message window, and only
  // its threads: the view's other kinds follow their own filters.
  if (
    typename === 'GraphqlSoupEmailThread' &&
    input.emailView != null &&
    input.emailView !== 'ALL'
  )
    return undefined;
  return soupFiltersForKind(input.filters ?? {}, typename);
}

/** Whether the cache evaluates `filters`, asked once per host and filters. */
function cacheEvaluates(
  host: Pick<CacheHost, 'entityFilter'>,
  filters: GraphqlEntityFilterAst
): Promise<GraphqlSoupInsertAnswer> {
  let known = EVALUATIONS.get(host);
  if (!known) {
    known = new Map();
    EVALUATIONS.set(host, known);
  }
  const id = JSON.stringify(filters);
  const asked = known.get(id);
  if (asked) return asked;
  const answer = askCache(host, filters, () => known.delete(id));
  known.set(id, answer);
  if (known.size > MAX_EVALUATIONS) {
    const oldest = known.keys().next().value;
    if (oldest !== undefined) known.delete(oldest);
  }
  return answer;
}

async function askCache(
  host: Pick<CacheHost, 'entityFilter'>,
  filters: GraphqlEntityFilterAst,
  forget: () => void
): Promise<GraphqlSoupInsertAnswer> {
  const result = await ResultAsync.fromPromise(
    host.entityFilter({
      filters,
      sortMethod: 'UPDATED_AT',
      sortDirection: 'DESC',
      limit: 1,
    }),
    (error) => error
  );
  // A failed or timed-out read (a cache busy as the page loads) says nothing
  // about the filters: ask again next time.
  if (result.isErr()) {
    forget();
    return 'unanswered';
  }
  return result.value.kind !== 'unsupported';
}

/** The inserted rows of one kind, kept while they match the list's filters. */
function createKindRows(options: {
  typename: string;
  input: Accessor<GraphqlSoupInitialInput | undefined>;
  keys: Accessor<readonly string[]>;
  selection: RecordSelection<GraphqlSoupItem>;
}): Accessor<readonly GraphqlSoupItem[]> {
  const live = createPredicateQuery<GraphqlSoupItem>({
    host: getGraphqlSoupCacheHost,
    // An inserted row is no part of how the list loads.
    pendingPhase: false,
    query: () => {
      const keys = options.keys();
      const filters = feedInsertFilters(options.input(), options.typename);
      if (
        keys.length === 0 ||
        !filters ||
        !graphqlSoupProjectionSupported() ||
        !getGraphqlSoupCacheHost()?.liveQueries
      )
        return;
      return {
        source: {
          filters,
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
        select: options.selection,
      };
    },
  });
  // The cache generation of the rows shown, so none outlives it.
  let shownGeneration = 0;
  return createMemo(
    (previous: readonly GraphqlSoupItem[]) => {
      const keys = options.keys();
      const status = live.status();
      const generation = live.generation();
      // A new view (keys, filters or host) keeps the rows already shown until
      // it answers, instead of blinking them out, and through a failed first
      // read, unless they were read under an earlier cache generation.
      const snapshot = live.data();
      if (status === 'loading' || (status === 'error' && !snapshot)) {
        if (generation !== shownGeneration) return NO_ROWS;
        const wanted = new Set(keys);
        return previous.filter((record) => wanted.has(soupItemKey(record)));
      }
      // A failed refresh keeps the last answer on screen.
      if ((status !== 'ready' && status !== 'error') || !snapshot)
        return NO_ROWS;
      shownGeneration = generation;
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

/**
 * The rows inserted into one list (`feed-inserts.ts`), read live from the
 * device cache and kept only while the cache says they match the list's own
 * filters. A rename, a delete or a row leaving the list (marked done, outside
 * its facets) updates them like the list's other cached rows.
 *
 * Each kind of row is evaluated against the list's filters for that kind
 * alone (`soupFiltersForKind`), so a list whose filters name kinds the cache
 * cannot evaluate (Home's calendar events and initiatives) still shows its
 * documents and channels. The engine decides membership for each key as
 * baseline evidence: a match stays, a non-match (including a deleted record)
 * goes, and a key whose facts it cannot evaluate is not shown. Nothing is
 * created until a row is inserted.
 *
 * `takes` says ahead of a read only whether the list's filters select the
 * row's kind and the cache evaluates them for it, so a row of a kind no list
 * could show is never read. Whether the row matches, and a list's own
 * `insertFilter` or `itemFilter`, are decided once it is read, so a list that
 * rejects it can still have it read. A cache that fails or times out the
 * question answers `unanswered`, which takes the row, and is asked again next
 * time.
 */
export function createFeedInsertRows(options: {
  input: Accessor<GraphqlSoupInitialInput | undefined>;
  keys: Accessor<readonly string[]>;
}): FeedInsertRows {
  const selection = selectRecords(SoupItemFieldsFragmentDoc);
  const typenames = createMemo(
    (): readonly string[] =>
      [...new Set(options.keys().map(keyTypename))].sort(),
    [],
    { equals: arrayEquals }
  );
  const kinds = mapArray(typenames, (typename) =>
    createKindRows({
      typename,
      input: options.input,
      keys: createMemo(
        (): readonly string[] =>
          options.keys().filter((key) => keyTypename(key) === typename),
        [],
        { equals: arrayEquals }
      ),
      selection,
    })
  );
  const rows = createMemo(
    (): readonly GraphqlSoupItem[] => {
      const byKey = new Map<string, GraphqlSoupItem>();
      for (const kind of kinds())
        for (const record of kind()) byKey.set(soupItemKey(record), record);
      if (byKey.size === 0) return NO_ROWS;
      return options.keys().flatMap((key) => {
        const record = byKey.get(key);
        return record ? [record] : [];
      });
    },
    NO_ROWS,
    { equals: arrayEquals }
  );
  return {
    rows,
    takes: async (key) => {
      const filters = feedInsertFilters(
        untrack(options.input),
        keyTypename(key)
      );
      const host = getGraphqlSoupCacheHost();
      if (!filters || !host?.liveQueries || !graphqlSoupProjectionSupported())
        return false;
      return cacheEvaluates(host, filters);
    },
  };
}
