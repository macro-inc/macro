import { usePendingEntityAppearance } from '@app/features/entity-appearance/queries/pending-appearance';
import { usePending } from '@app/observability/flow';
import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry, type TraceContext } from '@macro-inc/observability';
import { until } from '@solid-primitives/promise';
import { type CombinedError, createRequest } from '@urql/core';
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
import { filter, pipe } from 'wonka';
import { firstOrAborted } from '../../../core/util/abort-signal';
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
  MailItemFieldsFragmentDoc,
  SoupDocument,
  type SoupInitialInput,
  SoupItemFieldsFragmentDoc,
  SoupItemPreviewFieldsFragmentDoc,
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
  getGraphqlSoupNetworkClient,
  graphqlSoupProjectionSupported,
  hasGraphqlCacheHost,
} from '../../../service-clients/service-storage/graphql-soup';
import { createUrqlInfiniteQuery } from '../../../urql-solid/create-urql-infinite-query';
import { TRACE_PARENT_CONTEXT_KEY } from '../../../urql-solid/trace-parent-exchange';
import type { UrqlInfiniteData } from '../../../urql-solid/types';
import { cacheReadSummary, type NextPageSkip } from '../../cache-read';
import { createHiddenDeferral } from '../../visible-refresh';
import { registerGraphqlSoupRevalidations } from './active-queries';
import {
  type FirstPageInput,
  inputForCursor,
  requestPolicyFor,
} from './by-id-read';
import { soupCacheTelemetry } from './cache-activity-telemetry';
import { createByIdRead } from './create-by-id-read';
import { createPredicateQuery } from './create-predicate-query';
import type { SoupEntityRef } from './entity-input';
import { crmExternalWriteTypes } from './external-write-scope';
import { isCachedMailView } from './mail-view';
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

/** A Soup query declaration. The source owns page cursors and cache baselines. */
export type SoupLiveQueryInput = Omit<SoupInitialInput, 'expand'>;

export type SoupProjection = 'channel-list' | 'preview';

export type SoupLiveQueryOptions = {
  enabled?: boolean;
  networkPaused?: boolean;
  keepPreviousData?: boolean;
  /** Reuse local Mail evaluation beneath a grouped server query. */
  localOnly?: boolean;
  /**
   * `channel-list` selects bounded unread evidence for channel navigation;
   * `preview` selects rows without notifications, for lists that show none.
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
};

/** Whether a list may take its cached first page, for one input and client. */
type FreshDecision = { key: string; client: object; fresh: boolean };

const SOUP_DOCUMENTS = {
  'channel-list': ChannelListSoupDocument,
  preview: SoupPreviewPageDocument,
} satisfies Record<SoupProjection, unknown>;

const soupDocumentFor = (projection: SoupProjection | undefined) =>
  projection ? SOUP_DOCUMENTS[projection] : SoupDocument;

// A page result can carry the viewer without its `soup` field. Selection runs
// over every loaded page, so such a page reads as unloaded instead of failing
// the whole list.
const hasSoupPage = (
  page: SoupQuery | ChannelListSoupQuery | SoupPreviewPageQuery
): boolean => page.user?.soup != null;

type SoupPageQuery = SoupQuery | ChannelListSoupQuery | SoupPreviewPageQuery;

/** How many times an explicit refresh reads again after a reset replaced it. */
const REFRESH_RESTARTS = 3;

const NO_KEYS: ReadonlySet<string> = new Set();

const sameKeys = (a: ReadonlySet<string>, b: ReadonlySet<string>) =>
  a.size === b.size && [...a].every((key) => b.has(key));

/**
 * Reads up to `pages` pages of `input` through the cache client, which writes
 * their records to the cache, in `trace`. An abort rejects with the signal's
 * reason; a page that fails rejects with its error.
 */
async function readPagesThroughCache({
  document,
  input,
  pages,
  signal,
  trace,
}: {
  document: ReturnType<typeof soupDocumentFor>;
  input: FirstPageInput;
  pages: number;
  signal: AbortSignal;
  trace: TraceContext;
}): Promise<void> {
  const client = getGraphqlSoupClient();
  let cursor: string | null = null;
  for (let page = 0; page < pages; page += 1) {
    const variables: SoupQueryVariables = {
      input: inputForCursor(input, cursor),
    };
    const settled = await firstOrAborted(
      pipe(
        client.executeQuery(
          createRequest<SoupPageQuery, SoupQueryVariables>(document, variables),
          {
            requestPolicy: 'network-only',
            externalCacheWriteTypes: crmExternalWriteTypes(
              input.initial.filters
            ),
            [TRACE_PARENT_CONTEXT_KEY]: trace,
          }
        ),
        // The answer, as urql's own toPromise takes it.
        filter((result) => !result.stale && !result.hasNext)
      ),
      signal
    );
    if (settled.kind === 'aborted') {
      signal.throwIfAborted();
      return;
    }
    if (settled.kind === 'ended')
      throw new Error('Soup catch-up read ended without an answer');
    const { error, data } = settled.value;
    if (error) throw error;
    cursor = data?.user?.soup?.nextCursor ?? null;
    if (cursor === null) return;
  }
}

/** Owns network pages, live cache records, Mail cursors, and fallback selection.
 * Data is a non-suspending accessor of reactive GraphQL records, before UI mapping.
 * This is the one GraphQL Soup list source; feature code reads it through
 * `useSoupAstItemsQuery`.
 */
export function createSoupLiveQuery(
  request: Accessor<SoupLiveQueryInput | undefined>,
  options: Accessor<SoupLiveQueryOptions> = () => ({})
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

  let cacheGeneration = 0;
  let cacheObservation = 0;

  const firstPageInput = createMemo((): FirstPageInput | undefined => {
    const input = request();
    return input ? { initial: { ...input, expand: true } } : undefined;
  });
  const cacheFirstEntities = () => options().cacheFirstEntities !== undefined;
  const byId = createByIdRead({
    scope: firstPageInput,
    entities: () => options().cacheFirstEntities,
    canFetch: () => {
      const queryOptions = options();
      return (
        queryOptions.enabled !== false &&
        !queryOptions.localOnly &&
        !queryOptions.networkPaused
      );
    },
    generation: () => cacheGeneration,
  });
  const { readChain, landedDirect, directChoice } = byId;
  // Whether the server pages belong to the current cache generation. A landed
  // direct read's pages never came from the cache, so a cache reset or owner
  // change leaves them current.
  const baselineCurrent = () =>
    baselineGeneration() === cacheGeneration || landedDirect() !== undefined;
  const isSupported = () => firstPageInput() !== undefined;
  const inputKey = createMemo(() =>
    JSON.stringify([options().projection, firstPageInput()])
  );
  const staleTime = createMemo(() => options().staleTime);
  const fetches = createMemo(() => {
    const queryOptions = options();
    return (
      queryOptions.enabled !== false &&
      !queryOptions.localOnly &&
      readChain() !== undefined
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
  };
  type LocalProjection = {
    input: GraphqlSoupInput;
    generation: number;
    baselineKeys: ReadonlySet<string>;
    displayedKeys: ReadonlySet<string>;
    withoutEmail: boolean;
    records: GraphqlSoupItem[];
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
      // The cache's answers belonged to the previous generation; a by-ID
      // read waits for the new one (or its direct read) again.
      byId.reset();
      let revisionRequest = 0;
      const invalidateGeneration = () => {
        revisionRequest += 1;
        localRequest += 1;
        byId.reset();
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
        byId.reset();
        unsubscribeGeneration();
      });
    })
  );

  const selectPages = ({
    pages,
    pageParams,
  }: UrqlInfiniteData<
    SoupQuery | ChannelListSoupQuery | SoupPreviewPageQuery,
    string | null
  >): ServerProjection => {
    const soupPages = pages.filter(hasSoupPage);
    return {
      pageParams,
      // Accessors keep raw payloads outside deep store reconciliation. Rows from
      // live urql pages retain their field subscriptions; baselines are snapshots.
      records: () =>
        soupPages.flatMap<GraphqlSoupItem>((page) => page.user.soup.items),
      baseline: () =>
        soupPages.flatMap<GraphqlSoupItem>(
          (page) => querySnapshot(page).user.soup.items
        ),
    };
  };

  // Fence errors to the input scope that produced them. When cache-first
  // hydration disables the underlying urql query between scopes, the paused
  // observer retains its previous page error until the new scope's options are
  // applied; clearing `errorInputKey` before `createUrqlInfiniteQuery` runs
  // prevents that stale error from flashing back when a read chain re-enables.
  createComputed(
    on(
      inputKey,
      () => {
        setErrorInputKey(undefined);
      },
      { defer: true }
    )
  );

  const query = createUrqlInfiniteQuery<
    SoupQuery | ChannelListSoupQuery | SoupPreviewPageQuery,
    SoupQueryVariables,
    string | null,
    ServerProjection
  >(() => {
    const chain = readChain();
    const firstInput = firstPageInput();
    const firstInputKey = inputKey();
    const queryOptions = options();
    // The fetch-only transport for a direct read: it bypasses the cache
    // worker the read gave up waiting for, and admits nothing to it.
    const client = chain?.direct
      ? getGraphqlSoupNetworkClient()
      : getGraphqlSoupClient();

    return {
      query: queryDocument(),
      client,
      initialPageParam: null,
      context: {
        externalCacheWriteTypes: crmExternalWriteTypes(
          chain?.input.initial.filters
        ),
        soupChainGeneration: chain?.generation,
        // The cache reconciles a direct read's records with every write, so
        // a mutation has nothing to wait for from it.
        skipNetworkRevalidation: chain?.direct === true,
        // A direct read's requests join its own trace while it is in
        // flight; the view's flow has usually ended by a handoff.
        ...(chain?.direct
          ? { [TRACE_PARENT_CONTEXT_KEY]: byId.directTrace }
          : {}),
      },
      // Without a chain there is no input, so there are no variables either.
      ...(chain
        ? {
            variables: (cursor: string | null) => ({
              input: inputForCursor(chain.input, cursor),
            }),
            enabled: fetches() && !(chain.direct && queryOptions.networkPaused),
          }
        : { enabled: false as const }),
      getNextPageParam: (lastPage) =>
        hasSoupPage(lastPage)
          ? (lastPage.user.soup.nextCursor ?? undefined)
          : undefined,
      requestPolicy: requestPolicyFor(
        chain,
        queryOptions.networkPaused,
        answeredFresh()
      ),
      keepPreviousData: queryOptions.keepPreviousData ?? false,
      onResult: (result, page) => {
        byId.settleFirstPage(chain, result, page.pageIndex);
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
        if (metadata?.source === 'live-network' && page.pageIndex === 0)
          recordSoupNetworkAnswer(client, firstInputKey);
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

  const activeQueryError = (): CombinedError | undefined => {
    const chain = readChain();
    if (!query.error || !chain || errorInputKey() !== inputKey()) return;
    // A direct read that fails waits for the cache: its error isn't the list's.
    if (chain.direct && !landedDirect()) return;
    return query.error;
  };

  const isEnabled = () =>
    cacheFirstEntities()
      ? options().enabled !== false && !options().localOnly && isSupported()
      : query.isEnabled;

  const revalidationQueries = (): QueryRevalidation[] => {
    if (!isEnabled()) return [];
    if (cacheFirstEntities()) {
      const input = firstPageInput();
      return input ? [{ document: queryDocument(), variables: { input } }] : [];
    }
    const chain = readChain();
    if (!chain) return [];
    const cursors = new Set([null, ...(query.data?.pageParams ?? [])]);
    return [...cursors].map((cursor) => ({
      document: queryDocument(),
      variables: { input: inputForCursor(chain.input, cursor) },
    }));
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
    baselineCurrent() ? (query.data?.baseline() ?? []) : []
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
  const live = createPredicateQuery<GraphqlSoupItem>({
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
      };
    },
  });
  maintainedQueryAvailable = () =>
    live.status() !== 'idle' &&
    live.status() !== 'unsupported' &&
    live.status() !== 'error';
  // The records a landed direct read shows that the cache does not hold: a
  // baseline record the cache lacks is never a match.
  const directLacking = createMemo(
    (): ReadonlySet<string> => {
      const snapshot = live.data();
      if (!landedDirect() || live.status() !== 'ready' || !snapshot)
        return NO_KEYS;
      const held = new Set(snapshot.keys);
      const lacking = serverRecordKeys()
        .values()
        .filter((key) => !held.has(key))
        .toArray();
      return lacking.length ? new Set(lacking) : NO_KEYS;
    },
    NO_KEYS,
    { equals: sameKeys }
  );
  // Whether a write that updates the cache also updates this list: a local
  // Mail page that evaluates, or a maintained predicate query. Other lists
  // (unsupported filters, a cold cache) still read the server after writes.
  const cacheMaintained = (): boolean => {
    if (!hasGraphqlCacheHost()) return false;
    if (localSource()?.mailView)
      return localMailCurrent() && displayLocalProjection() !== undefined;
    // A folder list keeps its email rows from the server, and a maintained
    // query still loading leaves the server page on screen.
    // Records only a direct read showed are not in the cache, so its writes
    // don't reach them until the cache has read them too.
    return (
      options().localReconciliation !== 'without-email' &&
      live.status() === 'ready' &&
      directLacking().size === 0
    );
  };
  // A direct read's pages never reached the cache, so its copy of a record
  // can be the older one, and a record the cache lacks is still in the list:
  // the caller's IDs decide which records a by-ID read has.
  const withDirectKeys = (
    keys: readonly string[],
    server: readonly GraphqlSoupItem[]
  ): readonly string[] =>
    landedDirect() ? [...keys, ...server.map(soupItemKey)] : keys;
  const liveRecords = createMemo(
    () => {
      const snapshot = live.data();
      if (!snapshot) return [];
      const server = serverRecords();
      return materializeReconciledSoup(
        withDirectKeys(snapshot.keys, server),
        snapshot.records,
        server,
        directChoice()
      );
    },
    undefined,
    { equals: arrayEquals }
  );
  const maintainedDisplayedKeys = createMemo(
    () => new Set(liveRecords().map(soupItemKey))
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

  // Resubscribing after a network page can clear the predicate snapshot, so
  // the records on screen come from the scoped display projection: a failed
  // read does not refetch rows that are already resolved and still visible.
  byId.followCache({
    enabled: () => options().enabled !== false,
    holding: () =>
      query.isFetching || query.hasNextPage || activeQueryError() !== undefined,
    readable: () =>
      Boolean(getGraphqlSoupCacheHost()?.liveQueries && localSource()),
    status: live.status,
    known: () =>
      new Set(
        (displayLocalProjection()?.records ?? liveRecords()).map(soupItemKey)
      ),
  });
  byId.catchUp({
    ready: () => live.status() === 'ready',
    lacking: directLacking,
    read: (input, pages, signal, trace) =>
      readPagesThroughCache({
        document: untrack(queryDocument),
        input,
        pages,
        signal,
        trace,
      }),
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
              ...(mailView
                ? {}
                : {
                    keys: untrack(() => withDirectKeys(result.keys, records)),
                  }),
              choose: untrack(directChoice),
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
      // Once the maintained view has caught up, keep its row stores visible.
      // Switching from network objects on the first edit would strand readers
      // holding the original row and replace identities during the interaction.
      ((!maintainedQueryAvailable() ||
        live.data()?.revision !== currentCacheRevision()) &&
        !offline() &&
        !activeQueryError()?.networkError &&
        networkAuthorityInput === firstPageInput() &&
        networkAuthorityRevision() !== undefined &&
        networkAuthorityRevision() === currentCacheRevision()));

  // An overlay covers only the server rows that existed when it was evaluated.
  // New server pages must render immediately, even if the next evaluation stalls
  // or fails. Preserve covered decisions and local additions, then append new
  // rows in server-page order until a successful reconciliation orders the union.
  const displayData = createMemo((): GraphqlSoupItem[] | undefined => {
    const local = displayLocalProjection();
    if (networkIsAuthoritative()) {
      const fetched = query.data?.records();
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
    if (!local) return query.data?.records();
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
  // Why a next server page can't be asked for now; none of these is an error.
  const nextPageSkip = (): NextPageSkip | undefined => {
    if (!firstPageInput()) return 'unbuildable';
    const chain = readChain();
    if (!chain) return 'waiting';
    if (!query.hasNextPage) return 'no-next-page';
    return undefined;
  };
  /** Asks for the next server page; false when it was skipped. */
  const fetchServerNextPage = async (): Promise<boolean> => {
    const skip = untrack(nextPageSkip);
    if (skip) {
      cacheReadSummary.record(untrack(byId.surface), {
        kind: 'skipped',
        reason: skip,
      });
      return false;
    }
    await query.fetchNextPage();
    return true;
  };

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
            (query.data?.records().length ?? 0) < catchUp.rows
          ) {
            const pages = query.data?.pageParams.length ?? 0;
            inStepPageIndex = pages;
            if (!(await fetchServerNextPage())) return;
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
          baselineCurrent() &&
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
  return {
    cacheMaintained,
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
            return appearance ? { ...record, appearance } : record;
          }),
          pendingDeleteKeys(),
          soupItemKey
        )
      );
    }),
    fetchedRecords: () => query.data?.records() ?? [],
    cachedMail,
    error,
    fetchError: () => activeQueryError(),
    isSupported,
    isEnabled,
    hasPageData: () =>
      readChain() !== undefined &&
      baselineInputKey() === inputKey() &&
      baselineCurrent() &&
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
        await fetchServerNextPage();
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
          baseline: reconcile ? definition.records : local.records,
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
    refresh: async () => {
      const input = firstPageInput();
      if (input === undefined) return;
      // A fully cached lookup still participates in explicit refreshes. A
      // reset or owner handoff that replaces its chain cancels its request,
      // so it reads again in the new generation; a caller waiting for the
      // server's answer (a deletion guard) must not be released before it.
      for (
        let attempt = 0;
        cacheFirstEntities() && !readChain();
        attempt += 1
      ) {
        if (attempt === REFRESH_RESTARTS)
          throw new Error('Soup refresh kept being replaced by cache resets');
        byId.refreshThroughCache(input);
        const chain = readChain();
        const superseded = () =>
          firstPageInput() !== input || readChain() !== chain;
        await runWithOwner(owner, () =>
          until(
            () =>
              superseded() ||
              (!query.isFetching && (query.isSuccess || activeQueryError()))
          )
        );
        // A new scope is not the one this refresh was asked for.
        if (firstPageInput() !== input) return;
        if (readChain() !== chain) continue;
        const refreshError = activeQueryError();
        if (refreshError) throw refreshError;
        return;
      }
      // An explicit list refresh rebuilds the cursor chain in order. The
      // notification queue observes isFetching and waits for this to finish.
      await query.refetch({
        requestPolicy: 'network-only',
        throwOnError: true,
      });
    },
  };
}
