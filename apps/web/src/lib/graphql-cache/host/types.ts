import type { CacheAuthorityHost } from '../authority';
import type { TaskDependencyRecipe } from '../authority.generated';
import type { PeopleCache } from '../people/host';
import type { IdentityBindingWire, MutationInspection } from '../protocol';
/**
 * Transport-agnostic cache host interface consumed by the urql exchange and
 * imperative writers (websocket handlers). Implementations:
 * - worker-host.ts: browser (SharedWorker coordinator + elected WASM engine,
 *   or no-op fallback)
 * - tauri-host.ts (Phase 3b): Tauri IPC to the native engine
 */

import type { EntityResolverWire } from '../exchange/entity-resolvers';
import type {
  AffectedOperationsResult,
  CacheChangeHints,
  CachedQueryInstanceWire,
  CachedQueryVariantWire,
  CacheReadPriority,
  CacheRevision,
  CalendarCommitArgs,
  CalendarCommitCacheResult,
  CalendarRangeCacheArgs,
  CalendarRangeCacheResult,
  ChannelChange,
  ChannelCommitArgs,
  ChannelTimelineCacheArgs,
  ChannelTimelineCacheResult,
  ChannelTimelineCommitCacheResult,
  ChannelTimelineEvictArgs,
  ChannelTimelineEvictCacheResult,
  ChannelTimelineStatsCacheResult,
  ClaimedMutation,
  CommitOptimisticWriteResult,
  DeferOptimisticWriteResult,
  EnqueueOptimisticMutationResult,
  EntityFilterCacheArgs,
  EntityFilterCacheResult,
  HydrationResult,
  HydrationScope,
  MutationClaim,
  MutationSettlement,
  OptimisticLinkPatchWire,
  QueryRevalidationWire,
  QueryUpdate,
  QueryVariableFilter,
  ReadRecordsByKeysArgs,
  ReadRecordsByKeysResult,
  ReadResult,
  RecordFieldChange,
  RecordReadPriority,
  RollbackOptimisticWriteResult,
  SearchCacheArgs,
  SearchCachePage,
  WriteResult,
} from '../protocol';
import type { SyncHost } from '../sync-protocol';

export type EntityFilterOptions = {
  priority?: RecordReadPriority;
  signal?: AbortSignal;
};

export interface CacheReadArgs {
  /** urql operation key; registers the op for re-execution when set. */
  opKey?: number;
  query: string;
  operationName?: string;
  variables?: Record<string, unknown>;
  /** Prioritizes a pushed, user-visible refresh over incidental reads. */
  priority?: CacheReadPriority;
  /** Read-only synthetic entity relations compiled by the exchange. */
  entityResolvers?: readonly EntityResolverWire[];
}

export type CacheWatchArgs = CacheReadArgs & {
  opKey: number;
  since?: CacheRevision;
};

export interface InspectQueryArgs {
  query: string;
  operationName?: string;
  /** Response-key field path from the query root. */
  path: Array<{ field: string }>;
  /** OR-ed recursive partial matches applied before result materialization. */
  variableFilters?: QueryVariableFilter[];
}

/** Variables-only inspection always discovers every cached variant. */
export type InspectQueryVariantsArgs = Omit<
  InspectQueryArgs,
  'variableFilters'
>;

export interface CacheWriteArgs extends Omit<CacheReadArgs, 'priority'> {
  /** Capture before dispatch; the shared owner compares it before publication. */
  generation: string;
  data: unknown;
  /** Installs this active query's dependencies from the normalized response. */
  registerDependencies?: boolean;
  /** Opaque session tag; see protocol.ts `identity`. */
  identity?: string;
  /** What the response proves about a channel; stored in its transaction. */
  channelCommit?: ChannelCommitArgs;
  /**
   * A query result nobody waits for. The native host refuses it with
   * `CacheWriteSupersededError` when a mutation that committed after it was
   * sent changed one of its records; other hosts ignore it.
   */
  background?: boolean;
}

export interface CacheHydrateArgs
  extends Omit<CacheWriteArgs, 'opKey' | 'background'> {
  /** Reject a response from another account or cleared database before writing. */
  hydrationScope?: HydrationScope;
}

export interface EnqueueOptimisticMutationArgs
  extends Omit<CacheWriteArgs, 'channelCommit' | 'background'> {
  /** Caller-supplied RFC UUID used for explicit safe coalescing. */
  uuid: string;
  /** Opaque durable client correlation; never included in GraphQL variables. */
  clientMetadata?: Record<string, unknown>;
  identityBindings?: IdentityBindingWire[];
  taskDependencyRecipe?: TaskDependencyRecipe;
  linkPatches?: OptimisticLinkPatchWire[];
  /** Revalidations for relevant cached fields that could not be patched. */
  revalidations?: QueryRevalidationWire[];
  /**
   * `GraphqlCalendarEvent` keys whose occurrence set this mutation cannot
   * predict (for example a recurrence edit); calendar ranges report them
   * until the mutation settles.
   */
  uncertainCalendarEventKeys?: string[];
}

/** Lease request used for the claim attempted immediately after enqueue. */
export interface InitialMutationClaimArgs {
  owner: string;
  nowMs: number;
  leaseExpiresAtMs: number;
}

export type CacheChangeListener = (
  revision: CacheRevision,
  /** Missing metadata/proof IDs mean unknown; resets always refresh. */
  changes?: CacheChangeHints
) => void;

export type CacheChangeOptions = {
  /** Also observe background hydration without re-executing foreground queries. */
  includeHydration?: boolean;
};

/** Engine replacement is independent of whether durable cache data survived. */
export type CacheGenerationChange = {
  storage: 'preserved' | 'reset';
  /** Queued mutations can outlive the storage that queued them. Reset means
   * that some may be gone and that transaction IDs may start over. */
  queue: 'preserved' | 'reset';
};

export type AffectedOperationsListener = (
  opKeys: number[],
  fieldChanges?: RecordFieldChange[]
) => void;

export interface CacheHost {
  /** Shared permission ordering; required by the current browser/native runtime. */
  readonly authority?: CacheAuthorityHost;
  /** The host understands engine-maintained fragment query requests. */
  readonly liveQueries?: boolean;
  /**
   * The host shapes the live-view rows a request names (`liveQuery.row`).
   * May turn false once, when a native binary turns out not to have them;
   * a reply read after that was not shaped.
   */
  readonly liveQueryRows?: boolean;
  /** Stable id of this context; used to namespace operation ids. */
  readonly clientId: string;
  /** True for the storage-free fallback when browser cache APIs are unsupported,
   * and while `paused`. */
  readonly disabled?: boolean;
  /** Whether the cache engine is open now, and not `paused`. Writes made
   * before it opens wait for it (while paused they are refused), so a reader
   * that must see its write land last can check this. Absent on hosts that are
   * always ready. */
  isReady?(): boolean;
  /** Settles once the engine is open, or once this host stops trying (fails
   * or is disposed). Never rejects and never starts initialization. */
  whenReady?(): Promise<void>;
  /** Nothing can open the database for now. The host keeps its subscriptions
   * and serves again, without being replaced, once something can. */
  readonly paused?: boolean;

  /** Returns the current revision of the active cache-engine generation. */
  currentRevision(): Promise<CacheRevision>;
  /** Durable database identity, preserved across engine restarts and replaced
   * whenever the stored cache is cleared or recreated. */
  currentStorageGeneration(): Promise<string>;
  readQuery(args: CacheReadArgs): Promise<ReadResult>;
  /** Engine-owned document projection; absent on older/disabled runtimes. */
  watchQuery?(args: CacheWatchArgs): Promise<QueryUpdate>;
  /** Projects a bounded explicit set of normalized entity keys. */
  readRecordsByKeys(
    args: ReadRecordsByKeysArgs
  ): Promise<ReadRecordsByKeysResult>;
  /** Context-aware contact policy; absent on disabled/older host adapters. */
  readonly people?: PeopleCache;
  /** The streamed cache sync (`sync-protocol.ts`); absent on hosts that
   * cannot stream. */
  readonly sync?: SyncHost;
  /** Searches the compact write-through materialized projection. Aborting
   * `signal` releases a search the caller has superseded. */
  search(
    args: SearchCacheArgs,
    options?: { signal?: AbortSignal }
  ): Promise<SearchCachePage>;
  /** Evaluates an exact initial Soup filter page over complete local projections.
   * `priority` ranks a read without `liveQuery` with the typed search whose
   * rows it checks; only the browser engine orders by it. Aborting `signal`
   * ends the caller's wait, and a read still held for an owner is never sent. */
  entityFilter(
    args: EntityFilterCacheArgs,
    options?: EntityFilterOptions
  ): Promise<EntityFilterCacheResult>;
  /** Answers a calendar viewport from the local range index. */
  calendarRange(
    args: CalendarRangeCacheArgs
  ): Promise<CalendarRangeCacheResult>;
  /** Atomically applies calendar coverage, deletions, and sync state. */
  calendarCommit(
    args: CalendarCommitArgs,
    generation: string
  ): Promise<CalendarCommitCacheResult>;
  /** Answers one channel or thread page from the local timeline index. */
  channelTimeline(
    args: ChannelTimelineCacheArgs
  ): Promise<ChannelTimelineCacheResult>;
  /** Applies a channel commit that comes with no response. */
  channelTimelineCommit(
    args: ChannelCommitArgs,
    generation: string
  ): Promise<ChannelTimelineCommitCacheResult>;
  /** Removes the channels opened longest ago with their cached messages. */
  channelTimelineEvict(
    args: ChannelTimelineEvictArgs
  ): Promise<ChannelTimelineEvictCacheResult>;
  /** Counts the channels and entries the timeline index holds. */
  channelTimelineStats(): Promise<ChannelTimelineStatsCacheResult>;
  writeQuery(args: CacheWriteArgs): Promise<WriteResult>;
  /**
   * Stores a background query response and returns only fields not marked
   * `@cacheOnly`. Advances the internal revision for coherent reads without
   * notifying foreground subscribers unless the write resets cache identity.
   * Cache-only consumers can opt into hydration via onCacheChanged.
   */
  hydrateQuery(args: CacheHydrateArgs): Promise<HydrationResult>;
  /** Durably queues an optimistic mutation and claims the strict head. */
  enqueueOptimisticMutation(
    args: EnqueueOptimisticMutationArgs,
    claim: InitialMutationClaimArgs
  ): Promise<EnqueueOptimisticMutationResult>;
  /** Recovers variables for cached variants without materializing values. */
  inspectQueryVariants(
    args: InspectQueryVariantsArgs
  ): Promise<CachedQueryVariantWire[]>;
  /** Enumerates and materializes cached query field variants. */
  inspectQuery(args: InspectQueryArgs): Promise<CachedQueryInstanceWire[]>;
  /** Read-only queue snapshots, each with its current lease when claimed. */
  inspectMutations?(): Promise<MutationInspection[]>;
  /** Claims the oldest runnable mutation; later entries are never skipped. */
  claimNextMutation(
    owner: string,
    nowMs: number,
    leaseExpiresAtMs: number
  ): Promise<ClaimedMutation | undefined>;
  /** Retains a retryable mutation and releases its lease. */
  deferOptimisticWrite(
    transactionId: string,
    claim: MutationClaim,
    nextAttemptAtMs: number,
    error: string,
    serverFailure?: boolean
  ): Promise<DeferOptimisticWriteResult>;
  /** Atomically commits a claimed mutation's real network response. */
  commitOptimisticWrite(
    transactionId: string,
    claim: MutationClaim,
    args: Omit<CacheWriteArgs, 'channelCommit'>
  ): Promise<CommitOptimisticWriteResult>;
  /** Permanently fails a claimed mutation and drops its optimistic layer. */
  rollbackOptimisticWrite(
    transactionId: string,
    claim: MutationClaim,
    error: string,
    errorCode?: string
  ): Promise<RollbackOptimisticWriteResult>;
  /** Evict records by entity key (external/push updates); returns affected local op ids. */
  invalidate(keys: string[]): Promise<AffectedOperationsResult>;
  /** Apply explicit server-provided cache-deletion effects. */
  deleteRecords(
    keys: string[],
    authorityGeneration?: string
  ): Promise<AffectedOperationsResult>;
  /** urql teardown for an operation key. */
  teardown(opKey: number): Promise<void>;
  /** Wipe all cached state (logout). */
  clear(): Promise<CacheRevision>;

  /**
   * Subscribes to "these urql operation keys must re-execute" pushes
   * (local writes from other operations, other tabs, push invalidation).
   * Only keys belonging to this client are delivered. Returns unsubscribe.
   */
  onOpsAffected(cb: AffectedOperationsListener): () => void;

  /** Subscribes whenever the effective normalized-cache view changes. */
  onCacheChanged(
    cb: CacheChangeListener,
    options?: CacheChangeOptions
  ): () => void;

  /** Reports engine replacements and live storage resets. Durable checkpoints
   * must also validate currentStorageGeneration on startup: notifications are
   * not replayed and may precede a subscriber. */
  onCacheGenerationChanged(
    cb: (change: CacheGenerationChange) => void
  ): () => void;

  /** Reports, in every tab, each channel whose timeline a stored transaction
   * changed: a commit, a stamped write, an eviction, a reset, or an optimistic
   * write queued, settled or rolled back. Clearing the cache is reported by
   * onCacheGenerationChanged instead. */
  onChannelChanged(cb: (change: ChannelChange) => void): () => void;

  /**
   * The cache's owner answers again: after the host starts, after an owner
   * change that replaced the engine, and after one that was called off. For a
   * reader with no network to turn to, refused with
   * `isOwnerHandoffBlockedError` or ended by a `CacheRequestTimeoutError`
   * while it waited. Nothing is replayed to a late subscriber. Absent on a host
   * whose reads never wait for an owner.
   */
  onOwnerReady?(cb: () => void): () => void;

  /** Subscribes to final commit, rollback, or supersession events. */
  onMutationSettled(cb: (settlement: MutationSettlement) => void): () => void;

  dispose(): void;
}
