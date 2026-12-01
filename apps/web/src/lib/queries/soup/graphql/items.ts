import type { ChannelEntity } from '@entity';
import type { TraceContext } from '@macro-inc/observability';
import type { CombinedError } from '@urql/core';
import { type Accessor, createMemo, untrack } from 'solid-js';
import { arrayEquals } from '../../../core/util/compareUtils';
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
import type {
  GraphqlSoupInsertAnswer,
  GraphqlSoupRefreshOutcome,
} from './active-queries';
import { makeGraphqlSoupInput } from './ast';
import { finishChannelListRow, isChannelListRow } from './channel-list-row';
import type { GroupedSoupPaging } from './create-grouped-soup-live-query';
import type { PredicateQueryStatus } from './create-predicate-query';
import type { SoupLiveRecord } from './create-soup-live-query';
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
import { plainSoupRecord } from './plain-record';
import { soupItemKey } from './reconciliation';
import { createServerRowShaper } from './server-row-shaper';
import {
  graphqlSoupEntity,
  graphqlSoupRecordDisplayable,
  graphqlSoupRecordListed,
} from './soup-entity';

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
  /**
   * Refetches the currently loaded page chain from the network. A read that
   * says it went `unanswered` stopped reading before the server answered.
   */
  refresh: (trace?: TraceContext) => Promise<GraphqlSoupRefreshOutcome | void>;
  /** Refetches the first page, in `trace`, and later pages only where it moved
   * their start; false when the list reads nothing. Grouped lists have no
   * such page. */
  refreshFirstPage?: (
    trace: TraceContext,
    signal?: AbortSignal
  ) => Promise<boolean>;
  /** Whether the list has the row with this `soupItemKey` key. */
  holds?: (key: string) => boolean;
  /** The identity this list takes feed inserts under, while it takes them. */
  insertTarget?: () => FeedInsertTarget | undefined;
  /** Whether the list could show an inserted row with this key: its filters
   * select the row's kind, and the cache can evaluate them for it
   * (`unanswered` when the cache did not say). */
  takesInserts?: (key: string) => Promise<GraphqlSoupInsertAnswer>;
};

/** A finished channel-list row, as the projection lists it. */
type ChannelItem = {
  key: string;
  entity: ChannelEntity;
  timestamp: number | undefined;
};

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
    record: SoupLiveRecord;
    fetched?: GraphqlSoupItem;
    /** `fetched` shaped, on a channel-list view. */
    fetchedRow?: SoupLiveRecord;
    /** The order times a touched or notified page carries beside the row. */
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
        const raw = plainSoupRecord(record);
        if (listed.has(soupItemKey(raw))) return false;
        if (!accepts) return true;
        // Insert filters are still REST item predicates.
        const item = mapGraphqlSoupItem(raw, view);
        return item ? accepts(item) : false;
      });
    },
    [],
    { equals: arrayEquals }
  );
  // A channel-list view shows server rows (before the cache serves it, or
  // while the network is authoritative) as the rows the engine shapes.
  const shapeServerRow: (record: SoupLiveRecord) => SoupLiveRecord =
    createServerRowShaper();
  const shapesRows = createMemo(() => options().projection === 'channel-list');
  const records = createMemo((previous: ProjectionRow[]) => {
    const fetched = new Map<string, GraphqlSoupItem>(
      source.fetchedRecords().map((record) => [soupItemKey(record), record])
    );
    const visible = new Map<string, SoupLiveRecord>(fetched);
    for (const record of source.data() ?? [])
      visible.set(soupItemKey(record), record);
    for (const record of inserted()) visible.set(soupItemKey(record), record);
    const stamps = source.fetchedStamps();
    const old = new Map(previous.map((row) => [row.key, row]));
    const shapes = shapesRows();
    return [...visible].map(([key, visibleRecord]) => {
      const record = shapes ? shapeServerRow(visibleRecord) : visibleRecord;
      const row = old.get(key);
      const baseline = fetched.get(key);
      const fetchedRow =
        shapes && baseline ? shapeServerRow(baseline) : undefined;
      const stamp = stamps.get(key);
      return row?.record === record &&
        row.fetched === baseline &&
        row.fetchedRow === fetchedRow &&
        row.stamp === stamp
        ? row
        : { key, record, fetched: baseline, fetchedRow, stamp };
    });
  }, []);
  // Shaped channel-list rows skip the keyed projection: they are immutable,
  // so each new row object is finished once, outside any store.
  const keyedRecords = createMemo(
    () => records().filter((row) => !isChannelListRow(row.record)),
    [],
    { equals: arrayEquals }
  );
  // Each record is mapped to its entity once per record object and read
  // option; the fetched version reuses it when it is the same object.
  const projectedKeyed = createKeyedProjection(
    keyedRecords,
    (row) => row.key,
    ({ record, fetched, stamp }) => {
      const sort = sortMethod();
      const showSupportedForeignEntities = showForeign();
      const emailView = input()?.emailView;
      const rawRecord = plainSoupRecord(record as GraphqlSoupItem);
      // Page coverage counts every fetched row, shown or not.
      const options = {
        emailView,
        includeHidden: true,
        ...(stamp ? { stamps: stamp } : {}),
      };
      const entity = graphqlSoupEntity(rawRecord, options);
      const fetchedEntity = (() => {
        if (fetched === record) return entity;
        if (!fetched) return undefined;
        return graphqlSoupEntity(plainSoupRecord(fetched), options);
      })();
      const displayable = entity && graphqlSoupRecordDisplayable(rawRecord);
      return {
        key: soupItemKey(rawRecord),
        entity:
          displayable &&
          graphqlSoupRecordListed(rawRecord, { showSupportedForeignEntities })
            ? entity
            : undefined,
        // Cached Mail's group readers read every displayable row.
        rowEntity: emailView !== undefined && displayable ? entity : undefined,
        timestamp: fetchedEntity
          ? soupEntityTimestamp(fetchedEntity, sort)
          : undefined,
      };
    }
  );
  const channelItems = new WeakMap<
    ProjectionRow,
    {
      sort: SoupAstParams['sort_method'];
      fetched: SoupLiveRecord | undefined;
      item: ChannelItem;
    }
  >();
  const projectedChannels = createMemo(() => {
    const sort = sortMethod();
    return records().flatMap((row): ChannelItem[] => {
      if (!isChannelListRow(row.record)) return [];
      const entity = finishChannelListRow(row.record);
      // Sort by the fetched version, as the keyed path does: a local edit
      // must not move page coverage.
      const fetched = row.fetchedRow;
      const previous = channelItems.get(row);
      if (
        previous &&
        previous.sort === sort &&
        previous.fetched === fetched &&
        previous.item.entity === entity
      )
        return [previous.item];
      const item = {
        key: row.key,
        entity,
        timestamp:
          fetched && isChannelListRow(fetched)
            ? soupEntityTimestamp(finishChannelListRow(fetched), sort)
            : undefined,
      };
      channelItems.set(row, { sort, fetched, item });
      return [item];
    });
  });
  const projected = createMemo(() => [
    ...projectedKeyed(),
    ...projectedChannels(),
  ]);
  const byKey = createMemo(
    () => new Map(projected().map((item) => [item.key, item]))
  );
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
  const entitiesById = createMemo(() => {
    if (!source.cachedMail()) return undefined;
    return Object.fromEntries(
      visible().flatMap((row) =>
        'rowEntity' in row && row.rowEntity
          ? [[row.rowEntity.id, row.rowEntity] as const]
          : []
      )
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
          entitiesById: entitiesById(),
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
