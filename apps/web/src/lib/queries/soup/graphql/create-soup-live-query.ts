import { usePendingEntityAppearance } from '@app/features/entity-appearance/queries/pending-appearance';
import { usePending } from '@app/observability/flow';
import { fireAndForget } from '@core/util/fireAndForget';
import { Telemetry, type TraceContext } from '@macro-inc/observability';
import type { CombinedError } from '@urql/core';
import {
  type Accessor,
  batch,
  createComputed,
  createEffect,
  createMemo,
  createSignal,
  on,
  onCleanup,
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
  getGraphqlSoupNetworkClient,
  hasGraphqlCacheHost,
} from '../../../service-clients/service-storage/graphql-soup';
import { graphqlSoupProjectionSupported } from '../../../service-clients/service-storage/graphql-soup-transport';
import { createUrqlInfiniteQuery } from '../../../urql-solid/create-urql-infinite-query';
import {
  createPagedNetworkRevalidation,
  whileReading,
} from '../../../urql-solid/paged-network-revalidation';
import { lastSendOrder } from '../../../urql-solid/send-order';
import { TRACE_PARENT_CONTEXT_KEY } from '../../../urql-solid/trace-parent-exchange';
import type { UrqlInfiniteData } from '../../../urql-solid/types';
import { cacheReadSummary, type NextPageSkip } from '../../cache-read';
import {
  pendingEmailTrashKeys,
  restoredEmailKeys,
  unqueuedRestoreKeys,
} from '../../email/trash-visibility';
import { createHiddenDeferral } from '../../visible-refresh';
import { registerGraphqlSoupRevalidations } from './active-queries';
import {
  type FirstPageInput,
  inputForCursor,
  requestPolicyFor,
} from './by-id-read';
import { soupCacheTelemetry } from './cache-activity-telemetry';
import { CHANNEL_LIST_LIVE_ROW, type ChannelListRow } from './channel-list-row';
import { createByIdRead } from './create-by-id-read';
import { createPredicateQuery } from './create-predicate-query';
import {
  emailRestoreEvidence,
  withRestoredEmailRows,
} from './email-restore-rows';
import type { SoupEntityRef } from './entity-input';
import { soupExternalWriteTypes } from './external-write-scope';
import { isCachedMailView } from './mail-view';
import {
  recordSoupNetworkAnswer,
  soupNetworkAnswerFresh,
} from './network-freshness';
import {
  observeGraphqlSoupDeletions,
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
  /**
   * Read a later page again from the cursor the page before it now ends at,
   * once a read moves that page's last row (`repairContinuations`).
   */
  repairContinuations?: boolean;
  /** Runs as a write without the cache reads this list again, for state
   * that read replaces. */
  beforeNetworkRevalidation?: () => void;
};

/**
 * Each row once, where it first appears. A first page read again can take a
 * row up from a later page that was not read again: the first page's copy is
 * the newer one.
 */
function firstOfEachRow(items: GraphqlSoupItem[]): GraphqlSoupItem[] {
  const seen = new Set<string>();
  return items.filter((item) => {
    const key = soupItemKey(item);
    if (seen.has(key)) return false;
    seen.add(key);
    return true;
  });
}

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
  /** The background server pagination chain settled, including after reset. */
  onServerPageCatchUpSettled?: () => void;
};

/** Whether a list may take its cached first page, for one input and client. */
type FreshDecision = { key: string; client: object; fresh: boolean };

/** The generation of server pages a direct read fetched past the cache. */
const DIRECT_PAGES = 'direct';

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
 * item wins, as its row does. The channel-list and Spam and Trash documents
 * ask for none: their sorts carry no stamps. */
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

/** Whether `after` leaves out a thread `before` lists whose restore is not
 * queued yet. */
function restoredLeftOut(
  before: ReadonlySet<string>,
  after: ReadonlySet<string>
): boolean {
  for (const key of unqueuedRestoreKeys())
    if (before.has(key) && !after.has(key)) return true;
  return false;
}

// At Undo a thread its Trash had not queued yet shows from the cache's own
// evaluation; the Trash's prediction then lands before the restore's. The
// list keeps showing it until an evaluation includes the restore's, or the
// restore hold ends.
function keptForRestore<
  Projection extends {
    displayedKeys: ReadonlySet<string>;
    heldOver?: Projection;
  },
>(local: Projection): Projection | undefined {
  return local.heldOver &&
    restoredLeftOut(local.heldOver.displayedKeys, local.displayedKeys)
    ? local.heldOver
    : undefined;
}

/** Owns network pages, live cache records, Mail cursors, and fallback selection.
 * Data is a non-suspending accessor of reactive GraphQL records, before UI mapping.
 * This is the one GraphQL Soup list source; feature code reads it through
 * `useSoupItemsQuery`.
 */
export function createSoupLiveQuery(
  request: Accessor<SoupLiveQueryInput | undefined>,
  options: Accessor<SoupLiveQueryOptions> = () => ({}),
  hooks: SoupLiveQueryHooks = {},
  runtime = {
    getGraphqlSoupClient,
    getGraphqlSoupNetworkClient,
    getGraphqlSoupCacheHost,
    hasGraphqlCacheHost,
    graphqlSoupProjectionSupported,
  }
) {
  const {
    getGraphqlSoupClient,
    getGraphqlSoupNetworkClient,
    getGraphqlSoupCacheHost,
    hasGraphqlCacheHost,
    graphqlSoupProjectionSupported,
  } = runtime;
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
    return input ? soupFirstPageInput(input) : undefined;
  });
  const cacheFirstEntities = () => options().cacheFirstEntities !== undefined;
  const byId = createByIdRead({
    scope: firstPageInput,
    entities: () => options().cacheFirstEntities,
    canFetch: () => {
      const queryOptions = options();
      return queryOptions.enabled !== false && !queryOptions.networkPaused;
    },
    generation: () => cacheGeneration,
  });
  const { readChain, landedDirect } = byId;
  // Whether the server pages belong to the current cache generation. A landed
  // direct read's pages never came from the cache, so a cache reset or owner
  // change leaves them current until the cache's own answer replaces them: a
  // by-ID read shows one source's whole answer at a time, and that answer
  // moves the read to another chain, whose pages replace the direct ones.
  const baselineCurrent = () =>
    baselineGeneration() === cacheGeneration || landedDirect() !== undefined;
  // A direct read's pages, once the cache's answer has replaced them. They
  // stay in the query until the next chain's first page, but never show
  // beside the cache's rows.
  const replacedDirectPages = () =>
    baselineGeneration() === DIRECT_PAGES && landedDirect() === undefined;
  const isSupported = () => firstPageInput() !== undefined;
  const inputKey = createMemo(() =>
    soupListInputKey(options().projection, firstPageInput())
  );
  const staleTime = createMemo(() => options().staleTime);
  const fetches = createMemo(() => {
    const queryOptions = options();
    return queryOptions.enabled !== false && readChain() !== undefined;
  });
  // The observer reads its pages: a paused network stops a direct read's
  // requests, while the cache's client answers a paused read from the cache.
  const observerEnabled = () =>
    fetches() && !(readChain()?.direct && options().networkPaused);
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
    serverBaselineKeys: ReadonlySet<string>;
    /** Restored rows retained on baseline evidence, not a membership decision. */
    retainedRestoreKeys?: ReadonlySet<string>;
    /** Restored rows positively evaluated by this projection. */
    decidedRestoreKeys?: ReadonlySet<string>;
    displayedKeys: ReadonlySet<string>;
    withoutEmail: boolean;
    records: SoupLiveRecord[];
    mail?: {
      /** The immutable evidence used by this evaluation and its continuations. */
      definition: NonNullable<ReturnType<typeof localSource>>;
      restoreKeys: ReadonlySet<string>;
      nextCursor: string | null;
      revision: CacheRevision;
      optimistic: boolean;
      /** This projection contains no rows retained on server evidence alone. */
      complete: boolean;
      /** Position of the page's last row; null when the engine reports none. */
      edge: string | null;
    };
    /** An earlier evaluation shown in its place while it lists a thread an
     * Undo is restoring that this one, made before the restore's prediction
     * was in the cache, leaves out. */
    heldOver?: LocalProjection;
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
  let disposed = false;
  onCleanup(() => {
    disposed = true;
  });
  // The cache generation the server pages belong to, or DIRECT_PAGES for a
  // direct read's, which belong to none.
  const [baselineGeneration, setBaselineGeneration] = createSignal<
    number | typeof DIRECT_PAGES
  >();
  const [baselineInputKey, setBaselineInputKey] = createSignal<string>();
  const [errorInputKey, setErrorInputKey] = createSignal<string>();
  type ContinuationFailure = {
    inputKey: string;
    pageIndex: number;
    error: CombinedError;
    origin: 'explicit' | 'background';
  };
  type ContinuationAttempt = {
    promise?: Promise<unknown>;
    hasExplicit: boolean;
    minPageIndex?: number;
    sawPageResult: boolean;
    failure?: {
      inputKey: string;
      pageIndex: number;
      error: CombinedError;
    };
  };
  const [firstPageFailure, setFirstPageFailure] = createSignal<
    { inputKey: string; error: CombinedError } | undefined
  >();
  const [continuationFailure, setContinuationFailure] = createSignal<
    ContinuationFailure | undefined
  >();
  let activeContinuationAttempt: ContinuationAttempt | undefined;
  let startingContinuationAttempt: ContinuationAttempt | undefined;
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
        firstOfEachRow(
          soupPages.flatMap<GraphqlSoupItem>(
            (page) => serverSnapshot(page).user.soup.items
          )
        ),
      baseline: () =>
        firstOfEachRow(
          soupPages.flatMap<GraphqlSoupItem>(
            (page) => querySnapshot(page).user.soup.items
          )
        ),
      stamps: () => soupPageStamps(soupPages),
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
        setFirstPageFailure(undefined);
        setContinuationFailure(undefined);
        activeContinuationAttempt = undefined;
      },
      { defer: true }
    )
  );

  const currentContinuationAttempt = () =>
    startingContinuationAttempt ?? activeContinuationAttempt;
  const backgroundOnlyNextPage = () => {
    const attempt = currentContinuationAttempt();
    return attempt !== undefined && !attempt.hasExplicit;
  };
  const explicitNextPageInFlight = () =>
    currentContinuationAttempt()?.hasExplicit === true;
  const recordPageFailure = (
    firstInputKey: string,
    pageIndex: number,
    pageError: CombinedError | undefined
  ) => {
    if (pageIndex === 0) {
      setFirstPageFailure(
        pageError ? { inputKey: firstInputKey, error: pageError } : undefined
      );
      return;
    }
    const attempt = currentContinuationAttempt();
    const forActiveAttempt =
      untrack(() => query.isFetchingNextPage) &&
      attempt !== undefined &&
      attempt.minPageIndex !== undefined &&
      pageIndex >= attempt.minPageIndex;
    if (forActiveAttempt) attempt.sawPageResult = true;
    const current = untrack(continuationFailure);
    if (!pageError) {
      if (forActiveAttempt && attempt.failure?.pageIndex === pageIndex) {
        attempt.failure = undefined;
      }
      if (current?.pageIndex === pageIndex) setContinuationFailure(undefined);
      return;
    }
    const failure = { inputKey: firstInputKey, pageIndex, error: pageError };
    if (forActiveAttempt) {
      attempt.failure = failure;
      setContinuationFailure({
        ...failure,
        origin: attempt.hasExplicit ? 'explicit' : 'background',
      });
      return;
    }
    if (current?.pageIndex === pageIndex) {
      setContinuationFailure({ ...failure, origin: current.origin });
    }
  };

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
    const chain = readChain();
    const firstInput = firstPageInput();
    const firstInputKey = inputKey();
    const queryOptions = options();
    // The fetch-only transport for a direct read: it bypasses the cache
    // worker the read gave up waiting for, and admits nothing to it.
    const client = chain?.direct
      ? getGraphqlSoupNetworkClient()
      : getGraphqlSoupClient();
    // A direct read's requests join its own trace while it is in flight; the
    // view's flow has usually ended by a handoff. A fully cached lookup's
    // refresh sends its first request in the refresh's trace.
    const traceParent = chain?.direct ? byId.directTrace : byId.refreshTrace();

    return {
      query: queryDocument(),
      client,
      initialPageParam: null,
      context: {
        networkRevalidation: networkRevalidation(),
        externalCacheWriteTypes: soupExternalWriteTypes(
          chain?.input.initial.filters
        ),
        soupChainGeneration: chain?.generation,
        // The cache reconciles a direct read's records with every write, so
        // a mutation has nothing to wait for from it.
        skipNetworkRevalidation: chain?.direct === true,
        ...(traceParent ? { [TRACE_PARENT_CONTEXT_KEY]: traceParent } : {}),
      },
      // Without a chain there is no input, so there are no variables either.
      ...(chain
        ? {
            variables: (cursor: string | null) =>
              soupVariables(
                queryOptions.projection,
                inputForCursor(chain.input, cursor),
                firstInputKey
              ),
            enabled: observerEnabled(),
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
      repairContinuations: queryOptions.repairContinuations ?? false,
      onResult: (result, page) => {
        byId.settlePage(chain, result, page.pageIndex, page.pageParam);
        const metadata = normalizedCacheResultMetadata(result);
        if (result.data) {
          batch(() => {
            setBaselineGeneration(
              chain?.direct ? DIRECT_PAGES : cacheGeneration
            );
            setBaselineInputKey(firstInputKey);
          });
        }
        if (result.error) {
          setErrorInputKey(firstInputKey);
        }
        recordPageFailure(firstInputKey, page.pageIndex, result.error);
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
  createComputed(() => {
    if (!query.error) setFirstPageFailure(undefined);
    const attempt = currentContinuationAttempt();
    if (query.isFetchingNextPage) {
      if (attempt && attempt.minPageIndex === undefined) {
        attempt.minPageIndex = untrack(
          () => query.data?.pageParams.length ?? 0
        );
      }
      return;
    }
    if (!query.isFetchNextPageError) {
      setContinuationFailure(undefined);
    }
  });
  const activeFirstPageError = (): CombinedError | undefined => {
    const failure = firstPageFailure();
    return failure && failure.inputKey === inputKey()
      ? failure.error
      : undefined;
  };
  const activeContinuationFailure = (): ContinuationFailure | undefined => {
    const failure = continuationFailure();
    const chain = readChain();
    if (
      !failure ||
      !query.error ||
      (!query.isFetchNextPageError && !query.isFetchingNextPage) ||
      !chain ||
      failure.inputKey !== inputKey()
    )
      return;
    if (chain.direct && !landedDirect()) return;
    return failure;
  };
  const isStaleBackgroundError = (
    nextError: CombinedError,
    continuation: ContinuationFailure | undefined,
    previous: { owned: boolean; staleError?: CombinedError }
  ) =>
    (previous.owned && previous.staleError === nextError) ||
    (continuation?.origin === 'background' && nextError === continuation.error);
  const isBackgroundOwnedNextPageError = (
    nextError: CombinedError,
    page0Error: CombinedError | undefined,
    continuation: ContinuationFailure | undefined,
    previous: { owned: boolean; staleError?: CombinedError }
  ) => {
    if (continuation?.origin === 'explicit') return false;
    const recordedBackground = continuation?.origin === 'background';
    if (
      page0Error !== undefined &&
      recordedBackground &&
      nextError !== continuation.error
    ) {
      return false;
    }
    if (
      explicitNextPageInFlight() &&
      !isStaleBackgroundError(nextError, continuation, previous)
    ) {
      return false;
    }
    return backgroundOnlyNextPage() || recordedBackground || previous.owned;
  };
  // Classify continuation failures as background catch-up vs explicit Load More
  // using per-page attribution so first-page errors are never hidden during
  // catch-up, while background continuation failures stay hidden across live
  // re-executions and in-flight explicit retries.
  const backgroundNextPageFailure = createMemo<{
    owned: boolean;
    staleError?: CombinedError;
  }>(
    (previous) => {
      const nextError = query.error;
      const fetchingNext = query.isFetchingNextPage;
      const page0Error = activeFirstPageError();
      const continuation = activeContinuationFailure();
      const recordedBackground = continuation?.origin === 'background';

      if (!nextError)
        return { owned: fetchingNext && backgroundOnlyNextPage() };
      if (nextError === page0Error) {
        return recordedBackground
          ? { owned: true, staleError: continuation.error }
          : { owned: false };
      }

      if (query.isFetchNextPageError) {
        return isBackgroundOwnedNextPageError(
          nextError,
          page0Error,
          continuation,
          previous
        )
          ? { owned: true, staleError: nextError }
          : { owned: false };
      }

      if (!fetchingNext) return { owned: false };
      if (
        explicitNextPageInFlight() &&
        isStaleBackgroundError(nextError, continuation, previous)
      ) {
        return { owned: true, staleError: nextError };
      }
      const owned =
        backgroundOnlyNextPage() &&
        (!page0Error ||
          (recordedBackground && nextError === continuation.error));
      return owned ? { owned: true, staleError: nextError } : { owned: false };
    },
    { owned: false },
    {
      equals: (prev, next) =>
        prev.owned === next.owned && prev.staleError === next.staleError,
    }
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
      ? options().enabled !== false && isSupported()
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
    const chain = readChain();
    if (!chain) return [];
    const cursors = new Set([null, ...(query.data?.pageParams ?? [])]);
    return [...cursors].map((cursor) => ({
      document: queryDocument(),
      variables: soupVariables(
        options().projection,
        inputForCursor(chain.input, cursor),
        inputKey()
      ),
    }));
  };
  onCleanup(
    registerGraphqlSoupRevalidations(
      revalidationQueries,
      getGraphqlSoupClient,
      () => cacheMaintained(),
      () => request()?.filters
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

  // A restored server row remains part of the next local evaluation even if
  // another page replaces it first. The engine must decide its membership,
  // including incomplete evidence, before the display can hand it over.
  const restoreBaseline = createMemo<{
    input: FirstPageInput | undefined;
    generation: number;
    records: GraphqlSoupItem[];
  }>((previous) => {
    const input = firstPageInput();
    const records = serverRecords();
    const current = { input, generation: cacheGeneration, records };
    if (
      !previous ||
      previous.input !== input ||
      previous.generation !== cacheGeneration ||
      !input ||
      !('initial' in input) ||
      !isCachedMailView(input.initial?.emailView) ||
      options().localReconciliation === 'without-email'
    )
      return current;
    current.records = withRestoredEmailRows(
      records,
      previous.records,
      restoredEmailKeys()
    );
    return current;
  });
  const reconciliationRecords = createMemo(
    () => restoreBaseline().records,
    undefined,
    { equals: arrayEquals }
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
    // `VIEWED_UPDATED` compiles only for CRM-only lists (`item_filter_index`
    // `crm.rs`); other rows carry no view evidence, so their baseline is absent.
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
      : reconciliationRecords();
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
      baselineKeys: new Set(records.map(soupItemKey)),
      serverBaselineKeys: mailView
        ? serverRecordKeys()
        : new Set(records.map(soupItemKey)),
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
  const liveMaterialized = createMemo(() => {
    const snapshot = live.data();
    return snapshot
      ? materializeReconciledSoup(
          snapshot.keys,
          snapshot.records,
          serverRecords()
        )
      : undefined;
  });
  // Whether a write that updates the cache also updates this list: a local
  // Mail page that evaluates, or a maintained predicate query. Other lists
  // (unsupported filters, a cold cache) still read the server after writes.
  const cacheMaintained = (): boolean => {
    if (!hasGraphqlCacheHost()) return false;
    if (displayLocalProjection()?.mail)
      return (
        !hasUnpersistedPages(firstPageInput()) &&
        localMailCurrent() &&
        displayLocalProjection()?.mail?.complete === true &&
        !mailWithServerRestores() &&
        !hasRetainedRestoreRows()
      );
    // A folder list keeps its email rows from the server, and a maintained
    // query still loading leaves the server page on screen. A CRM contact
    // window that dropped a same-email contact is short of rows the server
    // would list only when the server has more, and it shows fewer than a
    // page while the index gave a full one, so only then writes read it again.
    const materialized = liveMaterialized();
    const limit = localSource()?.source.limit ?? 0;
    return (
      options().localReconciliation !== 'without-email' &&
      live.status() === 'ready' &&
      !(
        materialized?.droppedDuplicates &&
        query.hasNextPage &&
        materialized.records.length < limit &&
        (live.data()?.keys.length ?? 0) >= limit
      )
    );
  };
  const fetchedRecords = () =>
    replacedDirectPages() ? undefined : fetchedRows().records;
  const liveRecords = createMemo(
    () => liveMaterialized()?.records ?? [],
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
      serverBaselineKeys: baselineKeys,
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
    held: () =>
      new Set((live.data()?.records ?? []).map((row) => row.recordKey)),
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
      [...existing.serverBaselineKeys].every((key) =>
        serverRecordKeys().has(key)
      ) &&
      [...existing.baselineKeys].every((key) =>
        definition?.baselineKeys.has(key)
      ) &&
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
      // A direct read's pages show alone until the cache answers, and a host
      // without live queries never does: its rows would mix the two sources.
      (cacheFirstEntities() && readChain()?.direct) ||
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
    const shown = untrack(localProjection);
    const before = shown && (untrack(() => keptForRestore(shown)) ?? shown);
    const restoreKeys = new Set(
      mailView
        ? [
            ...untrack(restoredEmailKeys),
            ...(before?.decidedRestoreKeys ?? []),
            ...(before?.retainedRestoreKeys ?? []),
          ]
        : []
    );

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
                (record) =>
                  definition.serverBaselineKeys.has(soupItemKey(record)) &&
                  !result.keys.includes(soupItemKey(record))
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
            const legacyMail =
              result.kind === 'mail-page' && result.retainedKeys === undefined;
            const reconciledRecords = legacyMail
              ? withRestoredEmailRows(
                  selected.records,
                  records,
                  untrack(restoredEmailKeys)
                )
              : selected.records;
            const displayedKeys = new Set(reconciledRecords.map(soupItemKey));
            batch(() => {
              setLocalProjection({
                input: definition.input,
                generation: requestGeneration,
                baselineKeys: definition.baselineKeys,
                serverBaselineKeys: definition.serverBaselineKeys,
                ...emailRestoreEvidence(
                  restoreKeys,
                  reconciledRecords,
                  result.keys,
                  result.retainedKeys
                ),
                displayedKeys,
                heldOver:
                  result.kind === 'mail-page' &&
                  before?.mail &&
                  before.input === definition.input &&
                  before.generation === requestGeneration &&
                  untrack(() =>
                    restoredLeftOut(before.displayedKeys, displayedKeys)
                  )
                    ? before
                    : undefined,
                withoutEmail,
                ...(result.kind === 'mail-page'
                  ? {
                      mail: {
                        definition,
                        restoreKeys,
                        nextCursor: result.nextCursor,
                        revision: result.revision,
                        optimistic: result.optimistic,
                        complete: result.retainedKeys?.length === 0,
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
  const restoreProjection = createMemo(() => {
    const latest = localProjection();
    const local = latest && (keptForRestore(latest) ?? latest);
    if (!local?.retainedRestoreKeys?.size) return local;
    const restored = restoredEmailKeys();
    const serverKeys = serverRecordKeys();
    const expired = new Set(
      [...local.retainedRestoreKeys].filter(
        (key) => !restored.has(key) && !serverKeys.has(key)
      )
    );
    if (expired.size === 0) return local;
    // A completed positive decision survives hold expiry. A row borrowed
    // only from restore evidence does not, even if the next read stalls.
    const records = local.records.filter(
      (record) => !expired.has(soupItemKey(record))
    );
    return {
      ...local,
      records,
      displayedKeys: new Set(records.map(soupItemKey)),
    };
  });
  const currentLocalProjection = (): LocalProjection | undefined => {
    const latest = restoreProjection();
    if (
      !latest ||
      latest.input !== firstPageInput() ||
      latest.generation !== cacheGeneration ||
      latest.withoutEmail !==
        (options().localReconciliation === 'without-email')
    )
      return undefined;
    return latest;
  };
  const displayLocalProjection = (): LocalProjection | undefined => {
    const local = currentLocalProjection();
    if (!local) return undefined;
    // A landed direct read's pages show alone: the cache's rows join them
    // only once its answer has replaced them, never beside them.
    if (cacheFirstEntities()) return landedDirect() ? undefined : local;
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
    // A server page read before a restore must not take its thread away.
    const restored = local.mail ? restoredEmailKeys() : undefined;
    const outdated = [...local.serverBaselineKeys].some(
      (key) =>
        !keys.has(key) &&
        !(
          (restored?.has(key) || local.decidedRestoreKeys?.has(key)) &&
          local.displayedKeys.has(key)
        )
    );
    if (!outdated) return local;
    // Nor when it also leaves out another thread: the evaluation stands
    // until the cache evaluates the list against that page.
    for (const key of new Set([
      ...(restored ?? []),
      ...(local.decidedRestoreKeys ?? []),
    ]))
      if (local.displayedKeys.has(key) && !keys.has(key)) return local;
    return undefined;
  };
  // While a restore brings threads back, a server page that leaves one out
  // the cache's evaluation shows was read before the restore: keep the
  // evaluation.
  const networkDropsRestoredRows = (): boolean => {
    const restored = restoredEmailKeys();
    const local = displayLocalProjection();
    const fetched = fetchedRecords();
    if (!local?.mail || !fetched) return false;
    const fetchedKeys = new Set(fetched.map(soupItemKey));
    for (const key of new Set([
      ...restored,
      ...(local.decidedRestoreKeys ?? []),
    ])) {
      if (local.displayedKeys.has(key) && !fetchedKeys.has(key)) return true;
    }
    return false;
  };
  const networkIsAuthoritative = (): boolean => {
    const local = displayLocalProjection();
    if (local?.mail?.optimistic) return false;
    if (networkDropsRestoredRows()) return false;
    return (
      hasUnpersistedPages(firstPageInput()) ||
      // Once the maintained view has caught up, keep its rows visible: switching
      // back to network rows on the first edit would replace every row's object
      // during the interaction.
      ((!maintainedQueryAvailable() ||
        live.data()?.revision !== currentCacheRevision()) &&
        !offline() &&
        !activeQueryError()?.networkError &&
        networkAuthorityInput === firstPageInput() &&
        networkAuthorityRevision() !== undefined &&
        networkAuthorityRevision() === currentCacheRevision())
    );
  };

  // Server rows as immutable values, each keeping its object while unchanged.
  const fetchedRows = createMemo<{
    input: FirstPageInput | undefined;
    generation: number;
    records: GraphqlSoupItem[] | undefined;
  }>((previous) => {
    const input = firstPageInput();
    const records = query.data?.records();
    const current = {
      input,
      generation: cacheGeneration,
      records: records && shareServerRows(records, previous?.records),
    };
    if (
      !current.records ||
      !previous?.records ||
      previous.input !== input ||
      previous.generation !== cacheGeneration ||
      !input ||
      !('initial' in input) ||
      !isCachedMailView(input.initial?.emailView) ||
      options().localReconciliation === 'without-email'
    )
      return current;
    const restored = restoredEmailKeys();
    if (restored.size === 0) return current;
    // Mail may mount after Undo with only a cached server page to show.
    // Until its first current-baseline evaluation, a server read started
    // before the restore cannot remove a row that already returned. Keep
    // only those restored emails, before their next surviving neighbour;
    // unrelated removals and the new page's ordering remain authoritative.
    // These remain server rows, never evidence for a cache restore snapshot.
    current.records = withRestoredEmailRows(
      current.records,
      previous.records,
      restored,
      currentLocalProjection()?.baselineKeys
    );
    return current;
  });
  // A new server page can restore an email before the local through-read
  // covers it. Bridge only that email: switching the entire list to the
  // server would discard earlier local restores and membership decisions.
  // Mixed rows are not cache evidence for a subsequent Trash/Undo snapshot.
  const mailWithServerRestores = createMemo(() => {
    const local = displayLocalProjection();
    if (!local?.mail) return undefined;
    const records = withRestoredEmailRows(
      local.records,
      fetchedRecords() ?? [],
      restoredEmailKeys(),
      local.baselineKeys
    );
    return records === local.records ? undefined : records;
  });
  // An overlay covers only the server rows that existed when it was evaluated.
  // New server pages must render immediately, even if the next evaluation stalls
  // or fails. Preserve covered decisions and local additions, then append new
  // rows in server-page order until a successful reconciliation orders the union.
  const displayData = createMemo((): SoupLiveRecord[] | undefined => {
    const local = displayLocalProjection();
    const restored = mailWithServerRestores();
    if (restored) return restored;
    if (networkIsAuthoritative()) {
      const fetched = fetchedRecords();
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
    if (!local) return fetchedRecords();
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
  observeGraphqlSoupDeletions(function* (keys) {
    if (!isEnabled()) return;
    for (const record of displayData() ?? localProjection()?.records ?? []) {
      const key = soupItemKey(record);
      if (keys.has(key)) yield key;
    }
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
  const fetchServerNextPage = async (
    origin: 'explicit' | 'background'
  ): Promise<boolean> => {
    const skip = untrack(nextPageSkip);
    if (skip) {
      cacheReadSummary.record(untrack(byId.surface), {
        kind: 'skipped',
        reason: skip,
      });
      return false;
    }
    const previousAttempt = activeContinuationAttempt;
    const candidate: ContinuationAttempt = {
      hasExplicit: origin === 'explicit',
      sawPageResult: false,
    };
    startingContinuationAttempt = candidate;
    let promise: Promise<unknown>;
    try {
      promise = query.fetchNextPage();
    } finally {
      startingContinuationAttempt = undefined;
    }
    let attempt: ContinuationAttempt;
    if (previousAttempt && previousAttempt.promise === promise) {
      attempt = previousAttempt;
      if (origin === 'explicit') {
        attempt.hasExplicit = true;
        if (attempt.failure) {
          setContinuationFailure({
            ...attempt.failure,
            origin: 'explicit',
          });
        }
      }
    } else {
      candidate.promise = promise;
      attempt = candidate;
      activeContinuationAttempt = attempt;
      if (origin === 'background' && !attempt.sawPageResult) {
        setContinuationFailure((current) =>
          current?.origin === 'explicit' ? undefined : current
        );
      }
    }
    try {
      await promise;
      if (
        activeContinuationAttempt === attempt &&
        attempt.hasExplicit &&
        !attempt.sawPageResult &&
        query.isFetchNextPageError
      ) {
        setContinuationFailure(undefined);
      }
    } finally {
      if (activeContinuationAttempt === attempt) {
        activeContinuationAttempt = undefined;
      }
    }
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
            serverCatchUp === catchUp &&
            catchUp.generation === pagingGeneration &&
            query.hasNextPage &&
            !offline() &&
            serverRecords().length < catchUp.rows
          ) {
            const pages = query.data?.pageParams.length ?? 0;
            inStepPageIndex = pages;
            if (!(await fetchServerNextPage('background'))) return;
            if ((query.data?.pageParams.length ?? 0) <= pages) return;
          }
        } finally {
          if (serverCatchUp === catchUp) serverCatchUp = undefined;
          hooks.onServerPageCatchUpSettled?.();
        }
      })(),
      'soup-live-query'
    );
  };
  // Mixed restore rows cannot supply snapshots, but the local cursor still
  // owns pagination and its background server continuation is non-blocking.
  const localMailPagination = () =>
    Boolean(displayLocalProjection()?.mail) &&
    (Boolean(mailWithServerRestores()) || !networkIsAuthoritative());
  // An overlay keeps display authority even after its local cursor ends.
  // The existing server continuation remains reachable in that state.
  const serverMailContinuation = () =>
    Boolean(mailWithServerRestores()) &&
    displayLocalProjection()?.mail?.nextCursor == null;
  const hasRetainedRestoreRows = () => {
    const local = displayLocalProjection();
    return Boolean(
      local?.retainedRestoreKeys &&
        [...local.retainedRestoreKeys].some(
          (key) => local.displayedKeys.has(key) && !serverRecordKeys().has(key)
        )
    );
  };
  const cachedMail = createMemo(
    () =>
      !mailWithServerRestores() &&
      !hasRetainedRestoreRows() &&
      localMailPagination()
  );
  const isFirstPageQueryError = (
    current: CombinedError | undefined,
    continuation: ContinuationFailure | undefined
  ) => {
    if (!current) return false;
    const page0Error = activeFirstPageError();
    return (
      current === page0Error ||
      (page0Error !== undefined &&
        !explicitNextPageInFlight() &&
        continuation?.origin === 'background' &&
        current !== continuation.error)
    );
  };
  const error = (): CombinedError | undefined => {
    const continuation = activeContinuationFailure();
    if (continuation?.origin === 'explicit') return continuation.error;
    const error = activeQueryError();
    const isFirstPageError = isFirstPageQueryError(error, continuation);
    // A local Mail list pages from the cache; the server page kept in step
    // behind it is retried on the next scroll and must not replace the list.
    if (
      error &&
      !isFirstPageError &&
      localMailPagination() &&
      backgroundNextPageFailure().owned
    )
      return undefined;
    // A background transport failure must not replace usable current-query
    // cache results (including an empty result) with the full-screen error state.
    // A normalized page is usable before local reconciliation finishes. Keep
    // server responses, uncached queries and failed continuation reads visible;
    // previous-filter or previous-generation pages are not fallback evidence.
    if (
      isResponseFreeNetworkError(error) &&
      options().enabled !== false &&
      isSupported() &&
      (!query.isFetchNextPageError || isFirstPageError) &&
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
    data: createMemo(() => {
      const displayed = displayData();
      const records =
        displayed && options().projection !== 'mail-folder'
          ? withoutPendingSoupEntities(
              displayed,
              pendingEmailTrashKeys(),
              soupItemKey
            )
          : displayed;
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
    fetchedRecords: () => fetchedRows().records ?? [],
    fetchedStamps: (): ReadonlyMap<string, SoupItemStampFieldsFragment> =>
      query.data?.stamps() ?? NO_STAMPS,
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
      fetchingMailPage() ||
      (!localMailPagination() && query.isFetchingNextPage),
    isFetchNextPageError: () => query.isFetchNextPageError,
    // Current-query cache results are usable data, not previous-tab
    // placeholders. In particular, local recomputation must not animate the
    // mobile tab-loading bar or make the view report that it has no data.
    isPlaceholderData: () => false,
    hasNextPage: () =>
      localMailPagination() && !serverMailContinuation()
        ? displayLocalProjection()?.mail?.nextCursor != null
        : query.hasNextPage,
    fetchNextPage: async () => {
      const local = displayLocalProjection();
      if (!local?.mail || !localMailPagination() || serverMailContinuation()) {
        inStepPageIndex = undefined;
        serverCatchUp = undefined;
        // Only explicit Load More owns this spinner; background catch-up does not.
        setFetchingMailPage(serverMailContinuation());
        try {
          await fetchServerNextPage('explicit');
        } finally {
          setFetchingMailPage(false);
        }
        return;
      }
      const mail = local.mail;
      if (!mail.nextCursor || fetchingMailPage()) return;
      const generation = pagingGeneration;
      const definition = mail.definition;
      // Hold expiry may prune a new display object without replacing the
      // evaluation or its cursor. Only a changed evaluation invalidates the read.
      const evaluationCurrent = () => {
        const current = displayLocalProjection();
        return (
          current?.input === local.input &&
          current.generation === local.generation &&
          current.mail?.definition === definition &&
          current.mail.nextCursor === mail.nextCursor &&
          current.mail.revision === mail.revision
        );
      };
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
          mail: { view: mailView, cursor: mail.nextCursor },
        });
        if (!evaluationCurrent()) return;
        if (result.kind === 'stale-cursor') {
          setLocalProjection(undefined);
          setLocalEvaluationTrigger((value) => value + 1);
          return;
        }
        if (result.kind !== 'mail-page') return;
        const reconcile =
          result.retainedKeys !== undefined &&
          result.endCursor &&
          definition.source.baseline?.length;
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
          if (!evaluationCurrent() || result.kind !== 'mail-page') return;
        }
        const keys = reconcile
          ? result.keys
          : [...local.displayedKeys, ...result.keys];
        const selected = await readSoupPage(host, {
          page: result,
          select: mailItemSelection,
          // A Mail view reads selected records; only channel lists shape rows.
          // Retained keys missing from the saved rows may borrow server rows
          // for display, without expanding the evaluated membership baseline.
          baseline: [
            ...serverRecords().filter((row) =>
              result.retainedKeys?.includes(soupItemKey(row))
            ),
            ...(reconcile
              ? definition.records
              : (local.records as GraphqlSoupItem[])),
          ],
          keys,
          mailView,
        });
        if (generation !== pagingGeneration) return;
        if (
          !evaluationCurrent() ||
          result.revision !== mail.revision ||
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
            ...emailRestoreEvidence(
              mail.restoreKeys,
              records,
              reconcile
                ? result.keys
                : [...(local.decidedRestoreKeys ?? []), ...result.keys],
              result.retainedKeys
            ),
            displayedKeys: new Set(keys),
            mail: {
              ...mail,
              nextCursor: result.nextCursor,
              revision: result.revision,
              // Pending writes shown on earlier pages are still pending.
              optimistic: mail.optimistic || result.optimistic,
              complete:
                (Boolean(reconcile) || mail.complete) &&
                result.retainedKeys?.length === 0,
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
        setContinuationFailure(undefined);
        activeContinuationAttempt = undefined;
        setLocalMailEdge(null);
        setLocalMailCurrent(false);
        if (mail) {
          setLocalProjection(undefined);
          setLocalEvaluationTrigger((value) => value + 1);
        }
      });
    },
    refresh: (trace?: TraceContext) =>
      byId.refresh(
        {
          refetch: async () => {
            // A pagination reset cancels a refetch, which then settles at once
            // on the pages it kept, before or after its request went out.
            const paging = pagingGeneration;
            // Each page the reread sends joins the refresh's trace, though it
            // sends after awaits that lose the browser's context.
            const reread = trace && whileReading(trace);
            try {
              const result = await query.refetch({
                requestPolicy: 'network-only',
                throwOnError: true,
                // A read already in flight may predate the write that asked
                // for this one: it starts once that settles instead of
                // joining it.
                fresh: true,
                ...(reread
                  ? { context: { [TRACE_PARENT_CONTEXT_KEY]: reread.context } }
                  : {}),
              });
              if (pagingGeneration !== paging) return 'cancelled';
              return {
                pages: result.data?.pageParams ?? [],
                from: result.refetchFrom,
              };
            } finally {
              reread?.end();
            }
          },
          settled: () =>
            !query.isFetching &&
            (query.isSuccess || activeQueryError() !== undefined),
          fetching: () => query.isFetching,
          lastSent: () => query.lastSendOrder,
          error: activeQueryError,
          enabled: observerEnabled,
          pages: () => query.data?.pageParams ?? [],
        },
        trace
      ),
    /**
     * Reads the first page again in `trace`, after any read already in
     * flight, and later pages only where it moved their start; false when the
     * list reads nothing. Once `signal` aborts, a read still waiting sends
     * nothing.
     */
    refreshFirstPage: async (
      trace: TraceContext,
      signal?: AbortSignal
    ): Promise<boolean> => {
      if (!fetches()) return false;
      // A read still waiting behind another settles without sending when
      // the deadline or a pagination reset stops it.
      const before = lastSendOrder();
      const reread = whileReading(trace);
      try {
        await query.refetch({
          requestPolicy: 'network-only',
          throwOnError: true,
          scope: 'first-page',
          fresh: true,
          signal,
          context: { [TRACE_PARENT_CONTEXT_KEY]: reread.context },
        });
      } finally {
        reread.end();
      }
      // Every refetch reads the first page first, so one that started after
      // this call read it; a Load More or an earlier refetch's later page
      // says nothing about it.
      if (query.refetchFrom < before)
        throw new Error('first page read stopped before it was sent');
      return true;
    },
  };
}
