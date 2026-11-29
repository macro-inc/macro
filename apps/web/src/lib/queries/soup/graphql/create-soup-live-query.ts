import { usePendingEntityAppearance } from '@app/features/entity-appearance/queries/pending-appearance';
import {
  firstRequestIn,
  TRACE_PARENT_CONTEXT_KEY,
} from '@app/lib/urql-solid/trace-parent-exchange';
import { usePending } from '@app/observability/flow';
import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry, type TraceContext } from '@macro-inc/observability';
import { until } from '@solid-primitives/promise';
import type { CombinedError } from '@urql/core';
import {
  type Accessor,
  batch,
  createComputed,
  createEffect,
  createMemo,
  createSignal,
  getOwner,
  on,
  onCleanup,
  runWithOwner,
  untrack,
} from 'solid-js';
import { NIL as NIL_UUID } from 'uuid';
import { arrayEquals } from '../../../core/util/compareUtils';
import { createBrowserOfflineSignal } from '../../../core/util/connectivity';
import { isResponseFreeNetworkError } from '../../../core/util/request-error';
import { querySnapshot } from '../../../graphql-cache/exchange/live-query';
import { normalizedCacheResultMetadata } from '../../../graphql-cache/exchange/normalized-cache-exchange';
import type { QueryRevalidation } from '../../../graphql-cache/exchange/optimistic';
import { selectRecords } from '../../../graphql-cache/exchange/record-selection';
import {
  type CacheRevision,
  MAX_MAIL_THROUGH_ROWS,
} from '../../../graphql-cache/protocol';
import { emailThreadSortTs } from '../../../service-clients/service-storage/email-thread-sort';
import {
  ChannelListItemFieldsFragmentDoc,
  ChannelListSoupDocument,
  type ChannelListSoupQuery,
  MailFolderSoupDocument,
  type MailFolderSoupQuery,
  type MailFolderSoupQueryVariables,
  MailItemFieldsFragmentDoc,
  SoupDocument,
  type SoupInitialInput,
  SoupItemFieldsFragmentDoc,
  SoupItemPreviewFieldsFragmentDoc,
  type SoupItemStampFieldsFragment,
  SoupPreviewPageDocument,
  type SoupPreviewPageQuery,
  type SoupQuery,
  type SoupQueryVariables,
} from '../../../service-clients/service-storage/graphql/generated/graphql';
import {
  type GraphqlSoupInput,
  type GraphqlSoupItem,
  getGraphqlSoupCacheHost,
  getGraphqlSoupClient,
  hasGraphqlCacheHost,
} from '../../../service-clients/service-storage/graphql-soup';
import { graphqlSoupProjectionSupported } from '../../../service-clients/service-storage/graphql-soup-transport';
import { createUrqlInfiniteQuery } from '../../../urql-solid/create-urql-infinite-query';
import {
  createPagedNetworkRevalidation,
  whileReading,
} from '../../../urql-solid/paged-network-revalidation';
import type { UrqlInfiniteData } from '../../../urql-solid/types';
import { createHiddenDeferral } from '../../visible-refresh';
import { registerGraphqlSoupRevalidations } from './active-queries';
import { soupCacheTelemetry } from './cache-activity-telemetry';
import { CHANNEL_LIST_LIVE_ROW, type ChannelListRow } from './channel-list-row';
import { createPredicateQuery } from './create-predicate-query';
import {
  buildGraphqlEntitiesSoupInput,
  type SoupEntityRef,
  soupEntityRefKey,
} from './entity-input';
import { crmExternalWriteTypes } from './external-write-scope';
import { isCachedMailView } from './mail-view';
import { missingSoupInputReason, SoupMissingInputError } from './missing-input';
import {
  recordSoupNetworkAnswer,
  soupNetworkAnswerFresh,
} from './network-freshness';
import {
  usePendingGraphqlSoupDeleteKeys,
  withoutPendingSoupEntities,
} from './optimistic-deletions';
import { readSoupPage } from './read-soup-page';
import {
  isLocallySortable,
  materializeReconciledSoup,
  soupItemKey,
  soupReconciliationBaseline,
  unreconciledServerRecords,
} from './reconciliation';
import { serverSnapshot, shareServerRows } from './server-snapshot';

/** A Soup query declaration. The source owns page cursors and cache baselines. */
export type SoupLiveQueryInput = Omit<SoupInitialInput, 'expand'>;

/** A record a Soup live query shows: selected, or a shaped channel-list row. */
export type SoupLiveRecord = GraphqlSoupItem | ChannelListRow;

export type SoupProjection = 'channel-list' | 'preview' | 'mail-folder';

/**
 * The first page a list reads for its input: always expanded rows. A key the
 * input already holds keeps its place, so the JSON matches the input's own.
 */
export function soupFirstPageInput(input: SoupLiveQueryInput): {
  initial: SoupInitialInput;
} {
  return { initial: { ...input, expand: true } };
}

/**
 * The key a list keys its freshness and persisted pages on. A change to it
 * reads the list again.
 */
export function soupListInputKey(
  projection: SoupProjection | undefined,
  firstPage: { initial: SoupInitialInput } | undefined
): string {
  return JSON.stringify([projection, firstPage]);
}

export type SoupLiveQueryOptions = {
  enabled?: boolean;
  networkPaused?: boolean;
  keepPreviousData?: boolean;
  /** Reuse local Mail evaluation beneath a grouped server query. */
  localOnly?: boolean;
  /**
   * `channel-list` selects bounded unread evidence for channel navigation;
   * `preview` selects rows without notifications, for lists that show none;
   * `mail-folder` selects Spam and Trash server pages like `preview`, plus
   * the row each page shows.
   */
  projection?: SoupProjection;
  /** Select known entities locally, then fetch only missing records. */
  cacheFirstEntities?: readonly SoupEntityRef[];
  /** Include indexed non-email rows while server pages supply email. */
  localReconciliation?: 'without-email';
  /**
   * Milliseconds a network answer for this first page stays fresh: a list
   * mounted within it reads the cached page and does not fetch it again.
   */
  staleTime?: number;
  /** Runs as a write without the cache reads this list again, for state
   * that read replaces. */
  beforeNetworkRevalidation?: () => void;
};

/** A list's first page as the server answered it. */
export type SoupFetchedFirstPage = {
  /** The list input the page was read for (`inputKey`). */
  inputKey: string;
  /** When the request left (epoch milliseconds). */
  requestedAt: number;
  /** The `soupItemKey` keys of the rows it lists. */
  keys: ReadonlySet<string>;
};

/** Calls a list makes back to its owner as its pages arrive. */
export type SoupLiveQueryHooks = {
  /** The server answered the list's first page. */
  onFirstPageFetched?: (page: SoupFetchedFirstPage) => void;
};

/** Whether a list may take its cached first page, for one input and client. */
type FreshDecision = { key: string; client: object; fresh: boolean };

const SOUP_DOCUMENTS = {
  'channel-list': ChannelListSoupDocument,
  preview: SoupPreviewPageDocument,
  'mail-folder': MailFolderSoupDocument,
} satisfies Record<SoupProjection, unknown>;

const soupDocumentFor = (projection: SoupProjection | undefined) =>
  projection ? SOUP_DOCUMENTS[projection] : SoupDocument;

// A 53-bit string hash (cyrb53): short, stable cache keys for long list keys.
const hashListKey = (key: string): string => {
  let h1 = 0xdeadbeef;
  let h2 = 0x41c6ce57;
  for (let i = 0; i < key.length; i += 1) {
    const code = key.charCodeAt(i);
    h1 = Math.imul(h1 ^ code, 2654435761);
    h2 = Math.imul(h2 ^ code, 1597334677);
  }
  h1 = Math.imul(h1 ^ (h1 >>> 16), 2246822507);
  h1 ^= Math.imul(h2 ^ (h2 >>> 13), 3266489909);
  h2 = Math.imul(h2 ^ (h2 >>> 16), 2246822507);
  h2 ^= Math.imul(h1 ^ (h1 >>> 13), 3266489909);
  return (4294967296 * (2097151 & h2) + (h1 >>> 0)).toString(36);
};

// A folder page keys the row it shows (`MailFolderSoup`'s `pagePreview`) by
// its list: the view and filters pick each thread's folder message, so an
// alias-filtered Trash and the whole Trash keep their own rows. Continuation
// pages share their first page's key.
/** A list page's request variables. */
export const soupVariables = (
  projection: SoupProjection | undefined,
  input: GraphqlSoupInput,
  listKey: string
): SoupQueryVariables | MailFolderSoupQueryVariables => {
  if (projection !== 'mail-folder') return { input };
  const view =
    'initial' in input
      ? input.initial?.emailView
      : input.continuation?.emailView;
  if (!view) throw new Error('a mail folder page needs an email view');
  return { input, page: `${view}:${hashListKey(listKey)}` };
};

// A page result can carry the viewer without its `soup` field. Selection runs
// over every loaded page, so such a page reads as unloaded instead of failing
// the whole list.
const hasSoupPage = (
  page:
    | SoupQuery
    | ChannelListSoupQuery
    | SoupPreviewPageQuery
    | MailFolderSoupQuery
): boolean => page.user?.soup != null;

/** The `soupItemKey` keys of the rows a page lists. */
const soupPageKeys = (
  page:
    | SoupQuery
    | ChannelListSoupQuery
    | SoupPreviewPageQuery
    | MailFolderSoupQuery
): ReadonlySet<string> =>
  new Set(hasSoupPage(page) ? page.user.soup.items.map(soupItemKey) : []);

const NO_STAMPS: ReadonlyMap<string, SoupItemStampFieldsFragment> = new Map();

/** The loaded pages' stamps by item key. A later page's stamp for the same
 * item wins, as its row does. The channel-list and mail-folder documents ask
 * for none. */
const soupPageStamps = (
  pages: readonly (
    | SoupQuery
    | ChannelListSoupQuery
    | SoupPreviewPageQuery
    | MailFolderSoupQuery
  )[]
): ReadonlyMap<string, SoupItemStampFieldsFragment> => {
  const stamps = new Map<string, SoupItemStampFieldsFragment>();
  for (const page of pages) {
    const soup = page.user.soup;
    if (!('stamps' in soup)) continue;
    for (const stamp of soup.stamps) {
      stamps.set(`${stamp.entityTypename}:${stamp.entityId}`, stamp);
    }
  }
  return stamps.size > 0 ? stamps : NO_STAMPS;
};

/** Owns network pages, live cache records, Mail cursors, and fallback selection.
 * Data is a non-suspending accessor of reactive GraphQL records, before UI mapping.
 * This is the one GraphQL Soup list source; feature code reads it through
 * `useSoupAstItemsQuery`.
 */
export function createSoupLiveQuery(
  request: Accessor<SoupLiveQueryInput | undefined>,
  options: Accessor<SoupLiveQueryOptions> = () => ({}),
  hooks: SoupLiveQueryHooks = {}
) {
  const owner = getOwner();
  const pendingDeleteKeys = usePendingGraphqlSoupDeleteKeys();
  const pendingAppearance = usePendingEntityAppearance();
  const offline = createBrowserOfflineSignal();
  const [fetchingMailPage, setFetchingMailPage] = createSignal(false);
  // The position of the last local Mail row loaded (a page's `endCursor`).
  // Cache writes re-read the page through it, so a scrolled list neither
  // collapses to its first page nor loses its last row when mail arrives
  // above it. Native engines that predate positions report none and re-read
  // the first page.
  const [localMailEdge, setLocalMailEdge] = createSignal<string | null>(null);
  // Bumped when the page chain starts over (new input, reset to the first
  // page), so paging still in flight then cannot restore the old depth.
  let pagingGeneration = 0;
  // The last local Mail evaluation for this input succeeded, so cache writes
  // keep the page current; incomplete or failed ones leave the network page.
  const [localMailCurrent, setLocalMailCurrent] = createSignal(false);

  const firstPageInput = createMemo(() => {
    const input = request();
    return input ? soupFirstPageInput(input) : undefined;
  });
  type EntityHydration = {
    scope: GraphqlSoupInput;
    generation: number;
    entities: readonly SoupEntityRef[];
    input: GraphqlSoupInput | undefined;
    trace?: TraceContext;
  };
  const [entityHydration, setEntityHydration] = createSignal<EntityHydration>();
  const cacheFirstEntities = () => options().cacheFirstEntities !== undefined;
  const networkInput = () => {
    if (!cacheFirstEntities()) return firstPageInput();
    const hydration = entityHydration();
    return hydration &&
      hydration.scope === firstPageInput() &&
      hydration.generation === cacheGeneration
      ? hydration.input
      : undefined;
  };
  const inputForCursor = (
    cursor: string | null
  ): GraphqlSoupInput | undefined => {
    const input = networkInput();
    if (!input || !('initial' in input) || !input.initial) return;
    if (cursor === null) return input;
    return {
      continuation: {
        cursor,
        expand: true,
        emailView: input.initial.emailView,
        sortDirection: input.initial.sortDirection,
      },
    };
  };
  let missingInputs = 0;
  // The input is gone; the last by-ID resolution still says which scope and
  // generation it belonged to, which tells a reset from an unresolved scope.
  const missingInputError = (cursor: string | null) =>
    untrack(() => {
      missingInputs += 1;
      const page = cursor === null ? 'first' : 'continuation';
      return new SoupMissingInputError(
        missingSoupInputReason({
          scope: firstPageInput(),
          generation: cacheGeneration,
          page,
          resolved: cacheFirstEntities() ? entityHydration() : undefined,
        }),
        page,
        missingInputs
      );
    });
  const isSupported = () => firstPageInput() !== undefined;
  const inputKey = createMemo(() =>
    soupListInputKey(options().projection, firstPageInput())
  );
  const staleTime = createMemo(() => options().staleTime);
  const fetches = createMemo(() => {
    const queryOptions = options();
    return (
      queryOptions.enabled !== false &&
      !queryOptions.localOnly &&
      networkInput() !== undefined
    );
  });
  // Decided once per list and client, when it first starts to fetch: a write
  // while it waited disabled may have made the answer stale, and a policy
  // change afterwards would discard the pages it loaded.
  const freshDecision = createMemo((previous?: FreshDecision) => {
    const key = inputKey();
    const client = getGraphqlSoupClient();
    if (previous?.key === key && previous.client === client) return previous;
    if (!fetches()) return previous;
    const freshFor = staleTime();
    const fresh = untrack(
      () =>
        freshFor !== undefined && soupNetworkAnswerFresh(client, key, freshFor)
    );
    return { key, client, fresh };
  });
  const answeredFresh = () => freshDecision()?.fresh ?? false;
  type ServerProjection = {
    pageParams: readonly (string | null)[];
    records: Accessor<GraphqlSoupItem[]>;
    baseline: Accessor<GraphqlSoupItem[]>;
    /** Touched and notified pages' order times, keyed as `soupItemKey`. */
    stamps: Accessor<ReadonlyMap<string, SoupItemStampFieldsFragment>>;
  };
  type LocalProjection = {
    input: GraphqlSoupInput;
    generation: number;
    baselineKeys: ReadonlySet<string>;
    displayedKeys: ReadonlySet<string>;
    withoutEmail: boolean;
    records: SoupLiveRecord[];
    mail?: {
      nextCursor: string | null;
      revision: CacheRevision;
      optimistic: boolean;
      /** Position of the page's last row; null when the engine reports none. */
      edge: string | null;
    };
  };
  type UnpersistedPage = {
    input: GraphqlSoupInput | undefined;
    generation: number;
    observation: number;
  };
  const [unpersistedPages, setUnpersistedPages] = createSignal<
    ReadonlyMap<number, UnpersistedPage>
  >(new Map());
  const [currentCacheRevision, setCurrentCacheRevision] = createSignal<
    CacheRevision | undefined
  >();
  const [networkAuthorityRevision, setNetworkAuthorityRevision] = createSignal<
    CacheRevision | undefined
  >();
  const [legacyLocalProjection, setLocalProjection] = createSignal<
    LocalProjection | undefined
  >();
  let maintainedProjection: Accessor<LocalProjection | undefined> | undefined;
  let maintainedQueryAvailable: Accessor<boolean> = () => false;
  const localProjection = () =>
    maintainedProjection?.() ?? legacyLocalProjection();
  const [localEvaluationTrigger, setLocalEvaluationTrigger] = createSignal(0);
  const queryDocument = () => soupDocumentFor(options().projection);
  const soupItemSelection = selectRecords(SoupItemFieldsFragmentDoc);
  const channelListItemSelection = selectRecords(
    ChannelListItemFieldsFragmentDoc
  );
  const previewItemSelection = selectRecords(SoupItemPreviewFieldsFragmentDoc);
  const projectionSelections = {
    'channel-list': channelListItemSelection,
    preview: previewItemSelection,
    // Folder pages never read locally; their rows select like previews.
    'mail-folder': previewItemSelection,
  } satisfies Record<SoupProjection, unknown>;
  const mailItemSelection = selectRecords(MailItemFieldsFragmentDoc);
  let localRequest = 0;
  let localEvaluationRunning = false;
  const [initialLocalEvaluation, setInitialLocalEvaluation] =
    createSignal(false);
  usePending('soup.local', initialLocalEvaluation);
  let initialLocalInput: GraphqlSoupInput | undefined;
  let initialLocalGeneration: number | undefined;
  let localEvaluationPending = false;
  let cacheGeneration = 0;
  let cacheObservation = 0;
  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });
  const [baselineGeneration, setBaselineGeneration] = createSignal<number>();
  const [baselineInputKey, setBaselineInputKey] = createSignal<string>();
  const [errorInputKey, setErrorInputKey] = createSignal<string>();
  let previousInitialInput: GraphqlSoupInput | undefined;
  let networkAuthorityInput: GraphqlSoupInput | undefined;
  // The server page fetched only to keep the server pages as deep as a local
  // Mail list (fetchNextPage). It never takes over from that list.
  let inStepPageIndex: number | undefined;
  let staleFallbackStartedAt: number | undefined;

  const recordAuthority = (
    source: 'network' | 'failed-network' | 'local' | 'stale-fallback'
  ) => soupCacheTelemetry.record(`authority-${source}`);
  const finishStaleFallback = (discarded = false) => {
    if (staleFallbackStartedAt !== undefined) {
      soupCacheTelemetry.record('stale-fallback', {
        durationMs: performance.now() - staleFallbackStartedAt,
        discarded,
      });
    }
    staleFallbackStartedAt = undefined;
  };

  const hasUnpersistedPages = (input: GraphqlSoupInput | undefined) =>
    [...unpersistedPages().values()].some(
      (page) => page.input === input && page.generation === cacheGeneration
    );
  const forgetUnpersistedPage = (index: number) => {
    setUnpersistedPages((pages) => {
      if (!pages.has(index)) return pages;
      const next = new Map(pages);
      next.delete(index);
      return next;
    });
  };
  const acknowledgeNetworkPage = async (
    index: number,
    page: UnpersistedPage,
    persistence: Promise<CacheRevision | undefined>
  ): Promise<void> => {
    let revision: CacheRevision | undefined;
    try {
      revision = await persistence;
    } catch {
      // A failed cache write cannot revoke the successful network snapshot.
      return;
    }
    if (
      revision === undefined ||
      disposed ||
      page.generation !== cacheGeneration ||
      page.input !== firstPageInput() ||
      unpersistedPages().get(index) !== page
    )
      return;
    batch(() => {
      // Cache pushes (including optimistic writes) can arrive before this ack.
      // Never rewind their watermark or republish/clear the visible row data.
      if (cacheObservation === page.observation) {
        setCurrentCacheRevision(revision);
        cacheObservation += 1;
      }
      networkAuthorityInput = page.input;
      setNetworkAuthorityRevision(revision);
      forgetUnpersistedPage(index);
    });
  };

  const cacheHostActive = createMemo(() => options().enabled !== false);
  createEffect(
    on(getGraphqlSoupCacheHost, (host) => {
      if (!host) return;
      cacheGeneration += 1;
      let revisionRequest = 0;
      const invalidateGeneration = () => {
        revisionRequest += 1;
        localRequest += 1;
        setCurrentCacheRevision(undefined);
        setNetworkAuthorityRevision(undefined);
        setLocalProjection(undefined);
        setBaselineGeneration(undefined);
        setUnpersistedPages(new Map());
        setLocalMailCurrent(false);
      };
      const observeCurrentRevision = async () => {
        const request = ++revisionRequest;
        const observedGeneration = cacheGeneration;
        const observedObservation = cacheObservation;
        try {
          const revision = await host.currentRevision();
          if (
            request === revisionRequest &&
            observedGeneration === cacheGeneration &&
            observedObservation === cacheObservation
          ) {
            setCurrentCacheRevision(revision);
          }
        } catch {
          // Keep network data usable while the local cache is unavailable.
        }
      };
      let onGenerationReset: (() => void) | undefined;
      // Keep generation fencing active even while disabled so a same-host
      // reset clears cached baselines and authority before a later re-enable.
      const unsubscribeGeneration = host.onCacheGenerationChanged(() => {
        soupCacheTelemetry.record('generation');
        cacheGeneration += 1;
        invalidateGeneration();
        onGenerationReset?.();
      });
      createEffect(
        on(cacheHostActive, (active) => {
          if (!active) return;
          let latestRevision: CacheRevision | undefined;
          // Every open tab shares one cache engine. A hidden tab keeps a dirty bit
          // instead of evaluating this list on each revision or engine replacement.
          const deferral = createHiddenDeferral(() => {
            if (latestRevision !== undefined)
              setCurrentCacheRevision(latestRevision);
            else fireAndForget(observeCurrentRevision(), 'soup-live-query');
          });
          onGenerationReset = () => {
            latestRevision = undefined;
            deferral.request();
          };
          const unsubscribeChanges = host.onCacheChanged(
            (revision) => {
              cacheObservation += 1;
              if (
                networkAuthorityRevision() !== undefined &&
                networkAuthorityRevision() !== revision &&
                staleFallbackStartedAt === undefined
              ) {
                staleFallbackStartedAt = performance.now();
                recordAuthority('stale-fallback');
              }
              latestRevision = revision;
              deferral.request();
            },
            // The authority watermark must observe the same writes as the live view.
            { includeHydration: true }
          );
          fireAndForget(observeCurrentRevision(), 'soup-live-query');
          onCleanup(() => {
            revisionRequest += 1;
            onGenerationReset = undefined;
            finishStaleFallback(true);
            deferral.dispose();
            unsubscribeChanges();
          });
        })
      );
      onCleanup(() => {
        revisionRequest += 1;
        finishStaleFallback(true);
        cacheGeneration += 1;
        unsubscribeGeneration();
      });
    })
  );

  const selectPages = ({
    pages,
    pageParams,
  }: UrqlInfiniteData<
    | SoupQuery
    | ChannelListSoupQuery
    | SoupPreviewPageQuery
    | MailFolderSoupQuery,
    string | null
  >): ServerProjection => {
    const soupPages = pages.filter(hasSoupPage);
    return {
      pageParams,
      // Read when called, not here: the observer caches this selection by page,
      // and a page keeps its object through in-place updates. Snapshots are
      // immutable and keep each unchanged row's object across results.
      records: () =>
        soupPages.flatMap<GraphqlSoupItem>(
          (page) => serverSnapshot(page).user.soup.items
        ),
      baseline: () =>
        soupPages.flatMap<GraphqlSoupItem>(
          (page) => querySnapshot(page).user.soup.items
        ),
      stamps: () => soupPageStamps(soupPages),
    };
  };

  // Fence errors to the input scope that produced them. When cache-first
  // hydration disables the underlying urql query between scopes, the paused
  // observer retains its previous page error until the new scope's options are
  // applied; clearing `errorInputKey` before `createUrqlInfiniteQuery` runs
  // prevents that stale error from flashing back when `networkInput` re-enables.
  createComputed(
    on(
      inputKey,
      () => {
        setErrorInputKey(undefined);
      },
      { defer: true }
    )
  );

  // Without the cache, a committed write reads this list again through its own
  // cursor chain: re-sending each loaded page with its old cursor would repeat
  // or drop the row at a boundary the write moved.
  const networkRevalidation = createPagedNetworkRevalidation(() => query, {
    client: getGraphqlSoupClient,
    chain: inputKey,
    reads: () => fetches() && !options().networkPaused,
    before: () => options().beforeNetworkRevalidation?.(),
  });

  const query = createUrqlInfiniteQuery<
    | SoupQuery
    | ChannelListSoupQuery
    | SoupPreviewPageQuery
    | MailFolderSoupQuery,
    SoupQueryVariables | MailFolderSoupQueryVariables,
    string | null,
    ServerProjection
  >(() => {
    const firstInput = firstPageInput();
    const firstInputKey = inputKey();
    const queryOptions = options();
    const client = getGraphqlSoupClient();
    const hydration = entityHydration();
    const trace =
      hydration &&
      hydration.scope === firstInput &&
      hydration.generation === cacheGeneration
        ? hydration.trace
        : undefined;

    return {
      query: queryDocument(),
      client,
      initialPageParam: null,
      context: {
        ...(trace ? { [TRACE_PARENT_CONTEXT_KEY]: trace } : {}),
        networkRevalidation: networkRevalidation(),
        externalCacheWriteTypes: crmExternalWriteTypes(
          networkInput()?.initial?.filters
        ),
      },
      variables: (cursor) => {
        const input = inputForCursor(cursor);
        if (!input) throw missingInputError(cursor);
        return soupVariables(queryOptions.projection, input, firstInputKey);
      },
      getNextPageParam: (lastPage) =>
        hasSoupPage(lastPage)
          ? (lastPage.user.soup.nextCursor ?? undefined)
          : undefined,
      enabled: fetches(),
      requestPolicy: queryOptions.networkPaused
        ? 'cache-only'
        : answeredFresh()
          ? 'cache-first'
          : 'cache-and-network',
      keepPreviousData: queryOptions.keepPreviousData ?? false,
      onResult: (result, page) => {
        const metadata = normalizedCacheResultMetadata(result);
        if (result.data) {
          batch(() => {
            setBaselineGeneration(cacheGeneration);
            setBaselineInputKey(firstInputKey);
          });
        }
        if (result.error) {
          setErrorInputKey(firstInputKey);
        }
        if (result.error && metadata?.source === 'live-network') {
          // The exchange keeps the rows already shown; a failed response's
          // partial data claims no authority over them or the local rows.
          recordAuthority('failed-network');
          return;
        }
        if (!result.data) return;
        if (metadata?.source === 'live-network' && page.pageIndex === 0) {
          recordSoupNetworkAnswer(client, firstInputKey);
          if (metadata.requestedAt !== undefined)
            hooks.onFirstPageFetched?.({
              inputKey: firstInputKey,
              requestedAt: metadata.requestedAt,
              keys: soupPageKeys(result.data),
            });
        }
        if (metadata?.source !== 'live-network') {
          // An affected/cache result already reflects local state. Its pending
          // network acknowledgement may no longer claim authority over it.
          forgetUnpersistedPage(page.pageIndex);
          return;
        }
        if (metadata.persistence) {
          if (
            page.pageIndex === inStepPageIndex &&
            untrack(displayLocalProjection)?.mail
          ) {
            forgetUnpersistedPage(page.pageIndex);
            return;
          }
          const pending: UnpersistedPage = {
            input: firstInput,
            generation: cacheGeneration,
            observation: cacheObservation,
          };
          localRequest += 1;
          batch(() => {
            setUnpersistedPages((pages) =>
              new Map(
                [...pages].filter(
                  ([, entry]) =>
                    entry.input === firstInput &&
                    entry.generation === cacheGeneration
                )
              ).set(page.pageIndex, pending)
            );
            // Retain pending Mail rows while the new server page is persisted.
            if (!untrack(localProjection)?.mail) setLocalProjection(undefined);
          });
          recordAuthority('network');
          finishStaleFallback();
          fireAndForget(
            acknowledgeNetworkPage(
              page.pageIndex,
              pending,
              metadata.persistence
            ),
            'soup-live-query'
          );
          return;
        }
        forgetUnpersistedPage(page.pageIndex);
        if (page.pageIndex !== 0 || !metadata.revision) return;
        networkAuthorityInput = firstInput;
        cacheObservation += 1;
        batch(() => {
          setCurrentCacheRevision(metadata.revision);
          setNetworkAuthorityRevision(metadata.revision);
          // Keep same-view Mail evidence while checking the new revision.
          // A server page cannot supersede an unsettled offline draft.
          if (!untrack(localProjection)?.mail) setLocalProjection(undefined);
        });
        recordAuthority('network');
        finishStaleFallback();
      },
      select: selectPages,
    };
  });

  // Stamp errors that bypass `onResult` (pagination, selection, or sync throw)
  // onto the active input scope when `query.error` transitions.
  createComputed(
    on(
      () => query.error,
      (nextError) => {
        setErrorInputKey(nextError ? untrack(inputKey) : undefined);
      }
    )
  );

  const activeQueryError = (): CombinedError | undefined =>
    query.error &&
    (!cacheFirstEntities() || networkInput() !== undefined) &&
    errorInputKey() === inputKey()
      ? query.error
      : undefined;

  const isEnabled = () =>
    cacheFirstEntities()
      ? options().enabled !== false && !options().localOnly && isSupported()
      : query.isEnabled;

  const revalidationQueries = (): QueryRevalidation[] => {
    if (!isEnabled()) return [];
    if (cacheFirstEntities()) {
      const input = firstPageInput();
      return input
        ? [
            {
              document: queryDocument(),
              variables: soupVariables(options().projection, input, inputKey()),
            },
          ]
        : [];
    }
    const cursors = new Set([null, ...(query.data?.pageParams ?? [])]);
    return [...cursors].flatMap((cursor) => {
      const input = inputForCursor(cursor);
      return input
        ? [
            {
              document: queryDocument(),
              variables: soupVariables(options().projection, input, inputKey()),
            },
          ]
        : [];
    });
  };
  onCleanup(
    registerGraphqlSoupRevalidations(
      revalidationQueries,
      getGraphqlSoupClient,
      () => cacheMaintained()
    )
  );

  // Capture membership/sort evidence for each published projection, so a later
  // cache revision cannot change the baseline of an in-flight reconciliation.
  const serverRecords = createMemo(() =>
    baselineGeneration() === cacheGeneration
      ? (query.data?.baseline() ?? [])
      : []
  );

  const serverRecordKeys = createMemo(
    () => new Set(serverRecords().map(soupItemKey))
  );

  const localSource = createMemo(() => {
    const input = firstPageInput();
    const queryOptions = options();
    if (
      queryOptions.enabled === false ||
      !graphqlSoupProjectionSupported() ||
      !input ||
      !('initial' in input) ||
      !input.initial ||
      (!cacheFirstEntities() && hasUnpersistedPages(input))
    )
      return;
    const initial = input.initial;
    if (!isLocallySortable(initial.sortMethod)) return;
    // Spam and Trash have no local membership or folder dates: their lists
    // are server pages, which a predicate over all mail would widen.
    if (initial.emailView && !isCachedMailView(initial.emailView)) return;
    const withoutEmail = queryOptions.localReconciliation === 'without-email';
    const mailView =
      !withoutEmail && isCachedMailView(initial.emailView)
        ? initial.emailView
        : undefined;
    const records = withoutEmail
      ? serverRecords().filter(
          (record) => record.__typename !== 'GraphqlSoupEmailThread'
        )
      : serverRecords();
    const baseline = soupReconciliationBaseline(
      records.map((record) => {
        if (!mailView || record.__typename !== 'GraphqlSoupEmailThread')
          return record;
        const timestamp = emailThreadSortTs(record, mailView);
        return { ...record, createdAt: timestamp, updatedAt: timestamp };
      }),
      initial.sortMethod
    );
    if (!baseline) return;
    return {
      input,
      records,
      withoutEmail,
      mailView,
      select: queryOptions.projection
        ? projectionSelections[queryOptions.projection]
        : soupItemSelection,
      row:
        queryOptions.projection === 'channel-list'
          ? CHANNEL_LIST_LIVE_ROW
          : undefined,
      source: {
        filters: withoutEmail
          ? {
              ...initial.filters,
              emailFilter: { tree: { literal: { threadId: NIL_UUID } } },
            }
          : (initial.filters ?? {}),
        sortMethod: initial.sortMethod,
        sortDirection: initial.sortDirection ?? 'DESC',
        limit: initial.limit ?? 20,
        baseline,
      },
    };
  });
  const live = createPredicateQuery<SoupLiveRecord>({
    host: getGraphqlSoupCacheHost,
    query: () => {
      const definition = localSource();
      if (
        !getGraphqlSoupCacheHost()?.liveQueries ||
        !definition ||
        definition.mailView ||
        !definition.source.baseline
      )
        return;
      return {
        source: { ...definition.source, baseline: definition.source.baseline },
        select: definition.select,
        ...(definition.row ? { row: definition.row } : {}),
      };
    },
  });
  maintainedQueryAvailable = () =>
    live.status() !== 'idle' &&
    live.status() !== 'unsupported' &&
    live.status() !== 'error';
  // Whether a write that updates the cache also updates this list: a local
  // Mail page that evaluates, or a maintained predicate query. Other lists
  // (unsupported filters, a cold cache) still read the server after writes.
  const cacheMaintained = (): boolean => {
    if (!hasGraphqlCacheHost()) return false;
    if (localSource()?.mailView)
      return localMailCurrent() && displayLocalProjection() !== undefined;
    // A folder list keeps its email rows from the server, and a maintained
    // query still loading leaves the server page on screen.
    return (
      options().localReconciliation !== 'without-email' &&
      live.status() === 'ready'
    );
  };
  const liveRecords = createMemo(
    () => {
      const snapshot = live.data();
      return snapshot
        ? materializeReconciledSoup(
            snapshot.keys,
            snapshot.records,
            serverRecords()
          )
        : [];
    },
    undefined,
    { equals: arrayEquals }
  );
  // A patched row is a new record object: keep the set while its keys hold.
  const maintainedDisplayedKeys = createMemo(
    () => new Set(liveRecords().map(soupItemKey)),
    undefined,
    {
      equals: (previous, next) =>
        previous.size === next.size &&
        [...next].every((key) => previous.has(key)),
    }
  );
  maintainedProjection = createMemo<LocalProjection | undefined>((previous) => {
    const snapshot = live.data();
    const input = firstPageInput();
    if (!snapshot || !input || !maintainedQueryAvailable()) {
      // A baseline refresh must not hide already selected members while the
      // predicate incorporates the new server page.
      if (
        cacheFirstEntities() &&
        previous?.input === input &&
        previous?.generation === cacheGeneration
      )
        return previous;
      return;
    }
    const withoutEmail = options().localReconciliation === 'without-email';
    const records = liveRecords();
    const baselineKeys = snapshot.baselineKeys ?? new Set<string>();
    const displayedKeys = maintainedDisplayedKeys();
    if (
      previous &&
      previous.input === input &&
      previous.generation === cacheGeneration &&
      previous.withoutEmail === withoutEmail &&
      previous.baselineKeys === baselineKeys &&
      previous.displayedKeys === displayedKeys &&
      previous.records === records
    )
      return previous;
    return {
      input,
      generation: cacheGeneration,
      baselineKeys,
      displayedKeys,
      withoutEmail,
      records,
    };
  });

  createEffect(() => {
    const entities = options().cacheFirstEntities;
    const input = firstPageInput();
    if (!entities || !input) return;
    if (options().enabled === false) return;
    const current = entityHydration();
    const cacheStatus = live.status();
    const sameScope =
      current?.scope === input && current.generation === cacheGeneration;
    // Keep variables and continuation cursors fixed through success or retry.
    if (
      sameScope &&
      (query.isFetching || query.hasNextPage || activeQueryError())
    )
      return;
    if (
      getGraphqlSoupCacheHost()?.liveQueries &&
      localSource() &&
      (cacheStatus === 'idle' || cacheStatus === 'loading')
    )
      return;
    // Resubscribing after a network page can clear the predicate snapshot.
    // Use the scoped display projection so a failed read does not refetch rows
    // that are already resolved and still visible.
    const known = new Set(
      (displayLocalProjection()?.records ?? liveRecords()).map(soupItemKey)
    );
    const requested = sameScope ? current.entities : [];
    const requestedKeys = new Set(requested.map(soupEntityRefKey));
    const missing = entities.filter((entity) => {
      const key = soupEntityRefKey(entity);
      return key !== undefined && !known.has(key) && !requestedKeys.has(key);
    });
    if (sameScope && missing.length === 0) return;
    const nextEntities = [...requested, ...missing];
    const lookup = buildGraphqlEntitiesSoupInput(nextEntities);
    setEntityHydration({
      scope: input,
      generation: cacheGeneration,
      entities: nextEntities,
      input: lookup?.initial
        ? { initial: { ...input.initial, filters: lookup.initial.filters } }
        : undefined,
    });
  });

  createEffect(() => {
    localEvaluationTrigger();
    const revision = currentCacheRevision();
    const definition = localSource();
    const input = firstPageInput();
    const requestId = ++localRequest;
    const requestGeneration = cacheGeneration;
    if (input !== previousInitialInput) {
      previousInitialInput = input;
      pagingGeneration += 1;
      setLocalProjection(undefined);
      setLocalMailEdge(null);
      setLocalMailCurrent(false);
    }
    // Server pages loaded while the network was authoritative.
    const loaded = definition?.records.length ?? 0;
    const edge = localMailEdge();
    const existing = untrack(localProjection);
    if (
      existing?.mail &&
      existing.input === input &&
      existing.generation === cacheGeneration &&
      existing.mail.revision === revision &&
      existing.mail.edge === edge &&
      [...existing.baselineKeys].every((key) => serverRecordKeys().has(key)) &&
      definition?.records.every(
        (record) =>
          existing.baselineKeys.has(soupItemKey(record)) ||
          existing.displayedKeys.has(soupItemKey(record))
      ) &&
      (existing.displayedKeys.size >= loaded ||
        existing.mail.nextCursor == null)
    )
      return;
    const host = getGraphqlSoupCacheHost();
    if (
      !definition ||
      !host ||
      revision === undefined ||
      (!definition.mailView &&
        (maintainedQueryAvailable() ||
          (networkAuthorityInput === input &&
            networkAuthorityRevision() === revision &&
            !offline() &&
            !activeQueryError()?.networkError)))
    ) {
      localEvaluationPending = false;
      if (!definition && !hasUnpersistedPages(input)) {
        setLocalProjection(undefined);
        setLocalMailCurrent(false);
      }
      return;
    }
    const {
      records,
      withoutEmail,
      mailView,
      source: { filters, sortMethod, sortDirection, limit, baseline },
    } = definition;
    if (localEvaluationRunning) {
      localEvaluationPending = true;
      return;
    }
    localEvaluationRunning = true;
    if (
      initialLocalInput !== input ||
      initialLocalGeneration !== cacheGeneration
    ) {
      initialLocalInput = input;
      initialLocalGeneration = cacheGeneration;
      setInitialLocalEvaluation(true);
    }
    localEvaluationPending = false;

    fireAndForget(
      (async () => {
        const startedAt = performance.now();
        let evaluatedRows = records.length;
        let retryCount = 0;
        let discarded = false;
        let outcome: 'success' | 'incomplete' | 'error' = 'incomplete';
        let through = edge;
        try {
          for (let attempt = 0; attempt < 3; attempt += 1) {
            if (requestId !== localRequest) {
              discarded = true;
              return;
            }
            let result = await host.entityFilter({
              filters,
              sortMethod,
              sortDirection,
              baseline,
              ...(!mailView
                ? { limit }
                : through
                  ? {
                      // At least as deep as the server pages already shown.
                      limit: Math.min(
                        Math.max(limit, loaded),
                        MAX_MAIL_THROUGH_ROWS
                      ),
                      mail: { view: mailView, through },
                    }
                  : { limit, mail: { view: mailView } }),
            });
            // A position from a replaced engine: read from the top instead.
            if (result.kind === 'stale-cursor' && through) {
              through = null;
              continue;
            }
            if (mailView) {
              if (result.kind === 'mail-page')
                evaluatedRows = result.keys.length;
            }
            if (
              mailView &&
              (result.kind === 'unsupported' || result.kind === 'incomplete')
            ) {
              if (!baseline) return;
              result = await host.entityFilter({
                filters,
                sortMethod,
                sortDirection,
                limit,
                baseline,
              });
            }
            if (result.kind !== 'reconciled' && result.kind !== 'mail-page')
              return;
            if (requestId !== localRequest) {
              discarded = true;
              return;
            }
            // Older native hosts accept but ignore the baseline on Mail reads.
            // Their omission cannot prove non-membership; retain the server list.
            if (
              result.kind === 'mail-page' &&
              result.retainedKeys === undefined &&
              records.some(
                (record) => !result.keys.includes(soupItemKey(record))
              )
            ) {
              setLocalProjection(undefined);
              return;
            }
            const selected = await readSoupPage(host, {
              page: result,
              select:
                result.kind === 'mail-page'
                  ? mailItemSelection
                  : definition.select,
              baseline: records,
              mailView,
            });
            if (requestId !== localRequest) {
              discarded = true;
              return;
            }
            if (selected.kind === 'stale') {
              discarded = true;
              retryCount += 1;
              setCurrentCacheRevision(selected.revision);
              continue;
            }
            const reconciledRecords = selected.records;
            batch(() => {
              setLocalProjection({
                input: definition.input,
                generation: requestGeneration,
                baselineKeys: new Set(records.map(soupItemKey)),
                displayedKeys: new Set(reconciledRecords.map(soupItemKey)),
                withoutEmail,
                ...(result.kind === 'mail-page'
                  ? {
                      mail: {
                        nextCursor: result.nextCursor,
                        revision: result.revision,
                        optimistic: result.optimistic,
                        edge: result.endCursor ?? null,
                      },
                    }
                  : {}),
                records: reconciledRecords,
              });
              // The next evaluation reads through this one's last row.
              if (result.kind === 'mail-page')
                setLocalMailEdge(result.endCursor ?? null);
              // Set here: a new edge reruns the effect, which supersedes
              // this request before its `finally`.
              if (mailView)
                setLocalMailCurrent(
                  result.kind === 'mail-page' &&
                    result.retainedKeys?.length === 0
                );
              // The filter, fragments, and final revision agree. A newer coherent
              // page is valid even if hydration advanced past the initial read.
              // Publish both result kinds' watermarks: the Mail guard avoids a
              // rescan, and reconnect cannot make an older network snapshot authoritative.
              setCurrentCacheRevision(result.revision);
            });
            outcome = 'success';
            recordAuthority('local');
            finishStaleFallback();
            return;
          }
        } catch {
          outcome = 'error';
          // Transient evaluation failures retain the last coherent projection,
          // including offline rows absent from the server fallback.
        } finally {
          // Only the latest request decides, after any stale-revision retries.
          if (mailView && requestId === localRequest && outcome !== 'success')
            setLocalMailCurrent(false);
          soupCacheTelemetry.record('local', {
            durationMs: performance.now() - startedAt,
            rows: evaluatedRows,
            error: outcome === 'error',
            incomplete: outcome === 'incomplete',
            retries: retryCount,
            discarded,
          });
          setInitialLocalEvaluation(false);
          localEvaluationRunning = false;
          if (localEvaluationPending) {
            localEvaluationPending = false;
            setLocalEvaluationTrigger((trigger) => trigger + 1);
          }
        }
      })(),
      'soup-live-query'
    );
  });

  // Retain same-query rows across revisions and page additions, not across a
  // query/generation change or removal of the baseline they were built from.
  // Publishing a replacement still requires all the revision checks above.
  const displayLocalProjection = (): LocalProjection | undefined => {
    const local = localProjection();
    if (
      !local ||
      local.input !== firstPageInput() ||
      local.generation !== cacheGeneration ||
      local.withoutEmail !== (options().localReconciliation === 'without-email')
    )
      return undefined;
    if (cacheFirstEntities()) return local;
    // A partial projection with no visible rows after pending deletes cannot
    // prove that a folder is empty (it could contain only email). Keep initial
    // loading/errors until the server establishes membership.
    if (
      local.withoutEmail &&
      !query.data &&
      local.records.every((record) =>
        pendingDeleteKeys().has(soupItemKey(record))
      )
    )
      return undefined;
    const keys = serverRecordKeys();
    for (const key of local.baselineKeys) {
      if (!keys.has(key)) return undefined;
    }
    return local;
  };
  const networkIsAuthoritative = (): boolean =>
    !displayLocalProjection()?.mail?.optimistic &&
    (hasUnpersistedPages(firstPageInput()) ||
      // Once the maintained view has caught up, keep its rows visible: switching
      // back to network rows on the first edit would replace every row's object
      // during the interaction.
      ((!maintainedQueryAvailable() ||
        live.data()?.revision !== currentCacheRevision()) &&
        !offline() &&
        !activeQueryError()?.networkError &&
        networkAuthorityInput === firstPageInput() &&
        networkAuthorityRevision() !== undefined &&
        networkAuthorityRevision() === currentCacheRevision()));

  // Server rows as immutable values, each keeping its object while unchanged.
  const fetchedRows = createMemo((previous: GraphqlSoupItem[] | undefined) => {
    const records = query.data?.records();
    return records && shareServerRows(records, previous);
  });
  // An overlay covers only the server rows that existed when it was evaluated.
  // New server pages must render immediately, even if the next evaluation stalls
  // or fails. Preserve covered decisions and local additions, then append new
  // rows in server-page order until a successful reconciliation orders the union.
  const displayData = createMemo((): SoupLiveRecord[] | undefined => {
    const local = displayLocalProjection();
    if (networkIsAuthoritative()) {
      const fetched = fetchedRows();
      if (!cacheFirstEntities() || !local) return fetched;
      return [
        ...new Map(
          [...local.records, ...(fetched ?? [])].map((record) => [
            soupItemKey(record),
            record,
          ])
        ).values(),
      ];
    }
    if (!local) return fetchedRows();
    // Mail merges new server evidence in its ordered through-read. Appending
    // it here would bypass membership decisions and the local cursor order.
    if (local.mail) return local.records;
    const additions = unreconciledServerRecords(
      serverRecords(),
      local.baselineKeys,
      local.displayedKeys
    );
    return additions.length ? [...local.records, ...additions] : local.records;
  });

  // Keeps the server pages as deep as a local Mail list, so it stays as deep
  // when the network page becomes authoritative again. Load More raises the
  // rows wanted, and one chain fetches pages until the server has them: the
  // infinite query coalesces a next page requested while one is in flight.
  // Not awaited: the local page is what the user sees. A failed page ends the
  // chain, and the next Load More retries it; so does a restarted page chain.
  let serverCatchUp: { generation: number; rows: number } | undefined;
  const fetchServerPagesInStep = (rows: number) => {
    if (serverCatchUp?.generation === pagingGeneration) {
      serverCatchUp.rows = Math.max(serverCatchUp.rows, rows);
      return;
    }
    const catchUp = { generation: pagingGeneration, rows };
    serverCatchUp = catchUp;
    fireAndForget(
      (async () => {
        try {
          while (
            catchUp.generation === pagingGeneration &&
            query.hasNextPage &&
            !offline() &&
            (fetchedRows()?.length ?? 0) < catchUp.rows
          ) {
            const pages = query.data?.pageParams.length ?? 0;
            inStepPageIndex = pages;
            await query.fetchNextPage();
            if ((query.data?.pageParams.length ?? 0) <= pages) return;
          }
        } finally {
          if (serverCatchUp === catchUp) serverCatchUp = undefined;
        }
      })(),
      'soup-live-query'
    );
  };
  const cachedMail = createMemo(
    () => !networkIsAuthoritative() && Boolean(displayLocalProjection()?.mail)
  );
  const error = (): CombinedError | undefined => {
    const error = activeQueryError();
    // A local Mail list pages from the cache; the server page kept in step
    // behind it is retried on the next scroll and must not replace the list.
    if (query.isFetchNextPageError && cachedMail()) return undefined;
    // A background transport failure must not replace usable current-query
    // cache results (including an empty result) with the full-screen error state.
    // A normalized page is usable before local reconciliation finishes. Keep
    // server responses, uncached queries and failed continuation reads visible;
    // previous-filter or previous-generation pages are not fallback evidence.
    if (
      isResponseFreeNetworkError(error) &&
      options().enabled !== false &&
      isSupported() &&
      !query.isFetchNextPageError &&
      (displayLocalProjection() ||
        (query.data !== undefined &&
          baselineGeneration() === cacheGeneration &&
          baselineInputKey() === inputKey()))
    ) {
      return undefined;
    }
    return error ?? undefined;
  };
  createComputed(
    on(error, (queryError) => {
      if (queryError) {
        Telemetry.error(queryError, { graphqlOperation: 'Soup' });
      }
    })
  );

  const isLoading = () => {
    if (!query.isLoading) return false;
    const local = displayLocalProjection();
    if (!local) return true;
    // A partial local index cannot prove an empty list. Keep a true cold load
    // pending, but never make already visible cache rows wait for revalidation.
    return local.records.length === 0 && !offline() && !options().networkPaused;
  };
  usePending('soup.network', isLoading);
  // One overlaid row per record and pending appearance, so an update keeps the
  // object of every row it left alone.
  const appearanceRows = new WeakMap<
    object,
    { appearance: string; row: SoupLiveRecord }
  >();
  return {
    cacheMaintained,
    /** The first page input and projection this list reads now. */
    inputKey,
    revalidationQueries,
    /** Local predicate readiness is separate from network loading and membership completeness. */
    cacheStatus: () =>
      !getGraphqlSoupCacheHost()?.liveQueries || !localSource()
        ? ('unsupported' as const)
        : live.status(),
    queryScope: () => JSON.stringify([firstPageInput(), cacheGeneration]),
    localRevision: () => displayLocalProjection()?.mail?.revision,
    localOptimistic: () => displayLocalProjection()?.mail?.optimistic ?? false,
    data: createMemo(() => {
      const records = displayData();
      return (
        records &&
        withoutPendingSoupEntities(
          records.map((record) => {
            const type =
              record.__typename === 'GraphqlSoupDocument'
                ? 'document'
                : record.__typename === 'GraphqlSoupInitiative'
                  ? 'initiative'
                  : undefined;
            const appearance =
              type &&
              pendingAppearance(type, record.id, Boolean(activeQueryError()));
            if (!appearance) return record;
            const key = JSON.stringify(appearance);
            const cached = appearanceRows.get(record);
            if (cached?.appearance === key) return cached.row;
            const row = { ...record, appearance };
            appearanceRows.set(record, { appearance: key, row });
            return row;
          }),
          pendingDeleteKeys(),
          soupItemKey
        )
      );
    }),
    fetchedRecords: () => fetchedRows() ?? [],
    fetchedStamps: (): ReadonlyMap<string, SoupItemStampFieldsFragment> =>
      query.data?.stamps() ?? NO_STAMPS,
    cachedMail,
    error,
    fetchError: () => activeQueryError(),
    isSupported,
    isEnabled,
    hasPageData: () =>
      (!cacheFirstEntities() || networkInput() !== undefined) &&
      baselineInputKey() === inputKey() &&
      baselineGeneration() === cacheGeneration &&
      query.data !== undefined,
    isLoading,
    isFetching: () => query.isFetching,
    isFetchingNextPage: () =>
      fetchingMailPage() || (!cachedMail() && query.isFetchingNextPage),
    isFetchNextPageError: () => query.isFetchNextPageError,
    // Current-query cache results are usable data, not previous-tab
    // placeholders. In particular, local recomputation must not animate the
    // mobile tab-loading bar or make the view report that it has no data.
    isPlaceholderData: () => false,
    hasNextPage: () =>
      !networkIsAuthoritative() && displayLocalProjection()?.mail
        ? displayLocalProjection()?.mail?.nextCursor != null
        : query.hasNextPage,
    fetchNextPage: async () => {
      const local = displayLocalProjection();
      if (!local?.mail || networkIsAuthoritative()) {
        inStepPageIndex = undefined;
        await query.fetchNextPage();
        return;
      }
      if (!local.mail.nextCursor || fetchingMailPage()) return;
      const generation = pagingGeneration;
      const definition = localSource();
      const initial =
        'initial' in local.input ? local.input.initial : undefined;
      const host = getGraphqlSoupCacheHost();
      if (!definition?.mailView || !host || definition.input !== local.input)
        return;
      fetchServerPagesInStep(local.displayedKeys.size + (initial?.limit ?? 20));
      const { source, mailView } = definition;
      setFetchingMailPage(true);
      try {
        let result = await host.entityFilter({
          filters: source.filters,
          sortMethod: source.sortMethod,
          sortDirection: source.sortDirection,
          limit: source.limit,
          mail: { view: mailView, cursor: local.mail.nextCursor },
        });
        if (displayLocalProjection() !== local) return;
        if (result.kind === 'stale-cursor') {
          setLocalProjection(undefined);
          setLocalEvaluationTrigger((value) => value + 1);
          return;
        }
        if (result.kind !== 'mail-page') return;
        const definition = localSource();
        const reconcile =
          result.retainedKeys !== undefined &&
          result.endCursor &&
          definition?.source.baseline?.length;
        if (reconcile) {
          // A retained row may sit below the indexed cursor. Re-read the whole
          // window through the next page before publishing; append cannot keep
          // that union ordered and deduplication alone can produce no-op pages.
          result = await host.entityFilter({
            ...definition.source,
            limit: Math.min(
              local.displayedKeys.size + result.keys.length,
              MAX_MAIL_THROUGH_ROWS
            ),
            mail: { view: mailView, through: result.endCursor ?? undefined },
          });
          if (displayLocalProjection() !== local || result.kind !== 'mail-page')
            return;
        }
        const keys = reconcile
          ? result.keys
          : [...local.displayedKeys, ...result.keys];
        const selected = await readSoupPage(host, {
          page: result,
          select: mailItemSelection,
          // A Mail view reads selected records; only channel lists shape rows.
          baseline: reconcile
            ? definition.records
            : (local.records as GraphqlSoupItem[]),
          keys,
          mailView,
        });
        if (generation !== pagingGeneration) return;
        if (
          displayLocalProjection() !== local ||
          result.revision !== local.mail.revision ||
          selected.kind === 'stale'
        ) {
          // A cache write raced the page: read the list again through the
          // page's last row, at the new revision.
          batch(() => {
            setLocalMailEdge(result.endCursor ?? null);
            setLocalEvaluationTrigger((value) => value + 1);
          });
          return;
        }
        const records = selected.records;
        const edge = result.endCursor ?? null;
        // Together, so the evaluation sees the new edge already displayed.
        batch(() => {
          setLocalMailEdge(edge);
          setLocalMailCurrent(result.retainedKeys?.length === 0);
          setLocalProjection({
            ...local,
            baselineKeys: reconcile
              ? new Set(definition.records.map(soupItemKey))
              : local.baselineKeys,
            displayedKeys: new Set(keys),
            mail: {
              nextCursor: result.nextCursor,
              revision: result.revision,
              // Pending writes shown on earlier pages are still pending.
              optimistic:
                (local.mail?.optimistic ?? false) || result.optimistic,
              edge,
            },
            records,
          });
        });
      } finally {
        setFetchingMailPage(false);
      }
    },
    resetToInitialPage: () => {
      // Resetting server pages can invalidate the displayed projection's
      // baseline. Capture ownership before that happens, then clear its edge.
      const mail = localProjection()?.mail;
      pagingGeneration += 1;
      batch(() => {
        query.resetToInitialPage();
        setLocalMailEdge(null);
        setLocalMailCurrent(false);
        if (mail) {
          setLocalProjection(undefined);
          setLocalEvaluationTrigger((value) => value + 1);
        }
      });
    },
    refresh: async (trace?: TraceContext) => {
      const input = firstPageInput();
      if (input === undefined) return;
      // A fully cached lookup still participates in explicit refreshes.
      if (cacheFirstEntities() && !networkInput()) {
        setEntityHydration({
          scope: input,
          generation: cacheGeneration,
          entities: options().cacheFirstEntities ?? [],
          input,
          trace: trace ? firstRequestIn(trace) : undefined,
        });
        await runWithOwner(owner, () =>
          until(
            () =>
              firstPageInput() !== input ||
              (!query.isFetching && (query.isSuccess || activeQueryError()))
          )
        );
        if (firstPageInput() !== input) return;
        const refreshError = activeQueryError();
        if (refreshError) throw refreshError;
        return;
      }
      // An explicit list refresh rebuilds the cursor chain in order. The
      // notification queue observes isFetching and waits for this to finish.
      // It reads after the write that asked for it: a read already in flight
      // may predate the write, or be one the exchange gave up on, so this one
      // starts once that settles instead of joining it.
      const reread = trace && whileReading(trace);
      try {
        await query.refetch({
          requestPolicy: 'network-only',
          throwOnError: true,
          fresh: true,
          ...(reread
            ? { context: { [TRACE_PARENT_CONTEXT_KEY]: reread.context } }
            : {}),
        });
      } finally {
        reread?.end();
      }
    },
  };
}
