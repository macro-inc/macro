import type { TraceContext } from '@macro-inc/observability';
import type { CombinedError } from '@urql/core';
import { type Accessor, createMemo, createSignal, untrack } from 'solid-js';
import { arrayEquals } from '../../../core/util/compareUtils';
import { readRowSnapshot } from '../../../graphql-cache/exchange/live-query';
import type { QueryRevalidation } from '../../../graphql-cache/exchange/optimistic';
import type { CacheRevision } from '../../../graphql-cache/protocol';
import type { SoupApiItem } from '../../../service-clients/service-storage/generated/schemas';
import type { SoupItemStampFieldsFragment } from '../../../service-clients/service-storage/graphql/generated/graphql';
import {
  type GraphqlSoupItem,
  mapGraphqlSoupItem,
} from '../../../service-clients/service-storage/graphql-soup';
import { createKeyedProjection } from '../create-keyed-projection';
import { soupQueryExcludesDone } from '../excludes-done';
import type { SoupAstBody, SoupAstItemsData, SoupAstParams } from '../items';
import { soupEntityTimestamp } from '../page-timestamp';
import {
  mapApiSoupItemToEntity,
  mapSoupPageToEntityList,
} from '../transform-utils';
import type { GraphqlSoupInsertAnswer } from './active-queries';
import { makeGraphqlSoupInput } from './ast';
import type { GroupedSoupPaging } from './create-grouped-soup-live-query';
import type { PredicateQueryStatus } from './create-predicate-query';
import {
  createSoupLiveQuery,
  type SoupLiveQueryOptions,
} from './create-soup-live-query';
import { createGraphqlSoupDoneProjection } from './done-projection';
import { createFeedInsertRows } from './feed-insert-rows';
import {
  createFeedInsertList,
  type FeedInsertTarget,
  feedInsertKeys,
  settleSoupFeedInserts,
  soupFeedSort,
} from './feed-inserts';
import { usePendingGraphqlSoupDeleteKeys } from './optimistic-deletions';
import { usePendingGraphqlSoupDone } from './optimistic-done';
import { soupItemKey } from './reconciliation';

export type GraphqlSoupAstItemsQueryArgs = {
  params: SoupAstParams;
  body: SoupAstBody;
};

export type GraphqlSoupAstItemsQueryOptions = SoupLiveQueryOptions & {
  enabled: boolean;
  showSupportedForeignEntities?: boolean;
  /** Which rows inserted into a notified or touched feed this list takes, as
   * REST's insert predicates decide; every row when absent. */
  insertFilter?: (item: SoupApiItem) => boolean;
};

export type GraphqlSoupAstItemsQuery = {
  groupedPaging?: GroupedSoupPaging;
  /** Cache writes keep this list current. Grouped lists leave it out. */
  cacheMaintained?: Accessor<boolean>;
  /** Readiness of the local predicate, not proof of complete server membership. */
  cacheStatus?: Accessor<PredicateQueryStatus>;
  localRevision?: Accessor<CacheRevision | undefined>;
  localOptimistic?: Accessor<boolean>;
  revalidationQueries?: Accessor<readonly QueryRevalidation[]>;
  data: Accessor<SoupAstItemsData | undefined>;
  /** Latest GraphQL transport or application error. */
  error: Accessor<CombinedError | undefined>;
  /** Includes background failures hidden by the cached-data display policy. */
  fetchError?: Accessor<CombinedError | undefined>;
  /** False when the filter AST has no GraphQL translation. */
  isSupported: Accessor<boolean>;
  isEnabled: Accessor<boolean>;
  isLoading: Accessor<boolean>;
  isFetching: Accessor<boolean>;
  /** Excludes partial local predicate snapshots with no cached or fetched page. */
  hasPageData: Accessor<boolean>;
  isFetchingNextPage: Accessor<boolean>;
  /** The current error came from loading a continuation page. */
  isFetchNextPageError: Accessor<boolean>;
  isPlaceholderData: Accessor<boolean>;
  hasNextPage: Accessor<boolean>;
  fetchNextPage: () => Promise<void>;
  /** Discards loaded continuation pages while retaining the initial page. */
  resetToInitialPage: () => void;
  /** Refetches the currently loaded page chain from the network. */
  refresh: () => Promise<void>;
  /** Refetches only the loaded first page, in `trace`; false when the list
   * reads nothing. Grouped lists have no such page. */
  refreshFirstPage?: (trace: TraceContext) => Promise<boolean>;
  /** Whether the list has the row with this `soupItemKey` key. */
  holds?: (key: string) => boolean;
  /** The identity this list takes feed inserts under, while it takes them. */
  insertTarget?: () => FeedInsertTarget | undefined;
  /** Whether the list could show an inserted row with this key: its filters
   * select the row's kind, and the cache can evaluate them for it
   * (`unanswered` when the cache did not say). */
  takesInserts?: (key: string) => Promise<GraphqlSoupInsertAnswer>;
};

/**
 * Carry a touched or notified page's order time on the item, where REST pages
 * put it, so the entity mapper applies the optimistic floors to it and the
 * list sorts and buckets on it. Unstamped items keep the fields absent.
 */
function withStamp<T extends SoupApiItem>(
  item: T | null,
  stamp: SoupItemStampFieldsFragment | undefined
): T | null {
  if (!item || !stamp) return item;
  return {
    ...item,
    ...(stamp.touchedAt ? { touched_at: stamp.touchedAt } : {}),
    ...(stamp.notifiedAt ? { notified_at: stamp.notifiedAt } : {}),
  };
}

/** Translate the legacy REST-shaped request and project reactive Soup records. */
export function createGraphqlSoupAstItemsQuery(
  args: Accessor<GraphqlSoupAstItemsQueryArgs>,
  options: Accessor<GraphqlSoupAstItemsQueryOptions>
): GraphqlSoupAstItemsQuery {
  const input = createMemo(() => {
    try {
      return makeGraphqlSoupInput({ ...args(), cursor: null }).initial;
    } catch {
      // The public facade still chooses REST for untranslatable filter ASTs.
      return undefined;
    }
  });
  // Rows a new notification or the viewer's own create put at the top of a
  // server-sorted feed before its pages list them (`feed-inserts.ts`), read
  // live from the cache and only while they match this list's filters. A
  // first page that lists the row, or one requested well after the insert,
  // settles it for this list. Each input the list shows (a tab, a location)
  // takes and ends its own inserts.
  const insertList = createFeedInsertList();
  const source = createSoupLiveQuery(input, options, {
    onFirstPageFetched: (page) => {
      const sort = soupFeedSort(untrack(args).params.sort_method);
      if (sort) settleSoupFeedInserts(sort, insertList(page.inputKey), page);
    },
  });
  const sortMethod = createMemo(() => args().params.sort_method);
  const showForeign = createMemo(() => options().showSupportedForeignEntities);
  const pendingDeleteKeys = usePendingGraphqlSoupDeleteKeys();
  const pendingDone = usePendingGraphqlSoupDone();
  const projectDone = createGraphqlSoupDoneProjection();
  const excludesDone = createMemo(() => soupQueryExcludesDone([args().body]));

  // One keyed UI projection for network, live, and Mail rows. Retain the
  // fetched version separately: a local edit must not change page coverage.
  type ProjectionRow = {
    key: string;
    record: GraphqlSoupItem;
    fetched?: GraphqlSoupItem;
    stamp?: SoupItemStampFieldsFragment;
  };
  const feed = createMemo(() => soupFeedSort(sortMethod()));
  const insertKeys = createMemo(
    (): readonly string[] => {
      const sort = feed();
      return sort && options().enabled
        ? feedInsertKeys(sort, insertList(source.inputKey()))
        : [];
    },
    [],
    { equals: arrayEquals }
  );
  const insertRows = createFeedInsertRows({ input, keys: insertKeys });
  const insertFilter = createMemo(() => options().insertFilter);
  const inserted = createMemo(
    (): GraphqlSoupItem[] => {
      const rows = insertRows.rows();
      if (rows.length === 0) return [];
      const listed = new Set(
        [...source.fetchedRecords(), ...(source.data() ?? [])].map(soupItemKey)
      );
      const accepts = insertFilter();
      const view = { emailView: input()?.emailView };
      return rows.filter((record) => {
        const raw = readRowSnapshot(record);
        if (listed.has(soupItemKey(raw))) return false;
        if (!accepts) return true;
        const item = mapGraphqlSoupItem(raw, view);
        return item ? accepts(item) : false;
      });
    },
    [],
    { equals: arrayEquals }
  );
  const records = createMemo((previous: ProjectionRow[]) => {
    const fetched = new Map(
      source.fetchedRecords().map((record) => [soupItemKey(record), record])
    );
    const visible = new Map(fetched);
    for (const record of source.data() ?? [])
      visible.set(soupItemKey(record), record);
    for (const record of inserted()) visible.set(soupItemKey(record), record);
    const stamps = source.fetchedStamps();
    const old = new Map(previous.map((row) => [row.key, row]));
    return [...visible].map(([key, record]) => {
      const row = old.get(key);
      const baseline = fetched.get(key);
      const stamp = stamps.get(key);
      return row?.record === record &&
        row.fetched === baseline &&
        row.stamp === stamp
        ? row
        : { key, record, fetched: baseline, stamp };
    });
  }, []);
  // Retain raw SoupApiItems only for Mail views (consumed by `itemsById` when
  // cached Mail is active) so other views neither duplicate mapped rows nor
  // break `createKeyedProjection`'s structural equality check with closures.
  const mailItems = new Map<string, SoupApiItem>();
  const [mailItemsVersion, setMailItemsVersion] = createSignal(0);
  const projected = createKeyedProjection(
    records,
    (row) => row.key,
    ({ record, fetched, stamp }) => {
      const sort = sortMethod();
      const showSupportedForeignEntities = showForeign();
      const view = { emailView: input()?.emailView };
      const rawRecord = readRowSnapshot(record);
      const rawFetched =
        fetched === record
          ? rawRecord
          : fetched
            ? readRowSnapshot(fetched)
            : undefined;
      const item = withStamp(mapGraphqlSoupItem(rawRecord, view), stamp);
      const fetchedItem =
        rawFetched === rawRecord
          ? item
          : rawFetched
            ? withStamp(mapGraphqlSoupItem(rawFetched, view), stamp)
            : undefined;
      const key = soupItemKey(rawRecord);
      if (view.emailView !== undefined) {
        if (item) {
          if (mailItems.get(key) !== item) {
            mailItems.set(key, item);
            setMailItemsVersion((version) => version + 1);
          }
        } else if (mailItems.delete(key)) {
          setMailItemsVersion((version) => version + 1);
        }
      }
      return {
        key,
        entity: item
          ? mapSoupPageToEntityList(
              { items: [item], next_cursor: undefined },
              { showSupportedForeignEntities }
            )[0]
          : undefined,
        timestamp: fetchedItem
          ? soupEntityTimestamp(mapApiSoupItemToEntity(fetchedItem), sort)
          : undefined,
      };
    }
  );
  const byKey = createMemo(() => {
    const map = new Map(projected().map((item) => [item.key, item]));
    if (mailItems.size > 0) {
      for (const key of mailItems.keys()) {
        if (!map.has(key)) mailItems.delete(key);
      }
    }
    return map;
  });
  const visible = createMemo(
    () =>
      [...inserted(), ...(source.data() ?? [])].flatMap((record) => {
        const item = byKey().get(soupItemKey(record));
        return item ? [item] : [];
      }),
    undefined,
    { equals: arrayEquals }
  );
  const entities = createMemo(() =>
    visible().flatMap((item) => (item.entity ? [item.entity] : []))
  );
  const itemsById = createMemo(() => {
    if (!source.cachedMail()) return undefined;
    mailItemsVersion();
    return Object.fromEntries(
      visible().flatMap((row) => {
        const item = mailItems.get(row.key);
        return item ? [[mapApiSoupItemToEntity(item).id, item] as const] : [];
      })
    );
  });
  const oldestFetchedTimestamp = createMemo(() => {
    let oldest = Infinity;
    for (const record of source.fetchedRecords()) {
      const timestamp = byKey().get(soupItemKey(record))?.timestamp;
      if (timestamp !== undefined) oldest = Math.min(oldest, timestamp);
    }
    return Number.isFinite(oldest) ? oldest : undefined;
  });
  const hasData = createMemo(() => source.data() !== undefined);
  const data = createMemo((): SoupAstItemsData | undefined =>
    hasData()
      ? {
          entities: entities(),
          itemsById: itemsById(),
          cachedMail: source.cachedMail(),
          groups: undefined,
          oldestFetchedTimestamp: oldestFetchedTimestamp(),
        }
      : undefined
  );
  return {
    ...source,
    // The current input's page or its own inserts hold a row; a previous
    // input's rows kept on screen while it loads must not keep an insert
    // from it.
    holds: (key) =>
      inserted().some((record) => soupItemKey(record) === key) ||
      (source.hasPageData() && byKey().has(key)),
    insertTarget: () => (feed() ? insertList(source.inputKey()) : undefined),
    takesInserts: async (key) =>
      feed() !== undefined && options().enabled && insertRows.takes(key),
    data: createMemo(() =>
      projectDone(
        source.queryScope(),
        data(),
        pendingDone(),
        excludesDone(),
        pendingDeleteKeys()
      )
    ),
  };
}
