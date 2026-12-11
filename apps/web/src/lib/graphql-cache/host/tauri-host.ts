import type { MutationInspection } from '../protocol';

/**
 * Tauri CacheHost: talks to the native cache engine living in the Tauri
 * host process (graphql_cache_plugin) over invoke commands. The host
 * process is the single shared engine instance across all webviews/windows
 * (SharedWorker semantics); change pushes arrive as a broadcast tauri event
 * that every webview filters by its own clientId prefix — mirroring
 * worker-host.ts.
 */

import { invoke } from '@app/lib/tauri/invoke';
import { perfMark } from '@app/observability/perf-marks';
import { fireAndForget } from '@core/util/fireAndForget';
import { type Span, Telemetry } from '@macro-inc/observability';
import { emit, listen, type UnlistenFn } from '@tauri-apps/api/event';
import { ResultAsync } from 'neverthrow';
import {
  type AuthorityTransition,
  authorityClearedStorage,
  cacheAuthorityError,
  createAuthorityObserver,
  StaleCacheAuthorityError,
} from '../authority';
import { CacheAuthoritySchema } from '../authority.generated';
import { UNKNOWN_CACHE_GENERATION } from '../generation-mirror';
import type {
  AffectedOperationsResult,
  CacheChangeHints,
  CachedQueryInstanceWire,
  CachedQueryVariantWire,
  CacheRevision,
  CalendarCommitArgs,
  CalendarCommitCacheResult,
  CalendarRangeCacheArgs,
  CalendarRangeCacheResult,
  ClaimedMutation,
  CommitOptimisticWriteResult,
  DeferOptimisticWriteResult,
  EnqueueOptimisticMutationResult,
  EntityFilterCacheArgs,
  EntityFilterCacheResult,
  HydrationResult,
  LiveQueryUpdate,
  MutationClaim,
  MutationSettlement,
  ReadRecordsByKeysArgs,
  ReadRecordsByKeysResult,
  ReadResult,
  RecordFieldChange,
  RollbackOptimisticWriteResult,
  SearchCacheArgs,
  SearchCachePage,
  WriteResult,
} from '../protocol';
import {
  isRecordFieldChanges,
  parseCacheRevision,
  parseStorageGeneration,
  validateCacheSearchArgs,
  validateRecordSelectionKeys,
  withLiveRowShape,
} from '../protocol';
import type {
  SyncLaneState,
  SyncRunOutcome,
  SyncStartArgs,
} from '../sync-protocol';
import {
  emitNativeSchemaInit,
  emitNativeStorageResetRequired,
  type NativeSchemaInit,
  type NativeStorageResetRequired,
} from '../telemetry-otel';
import { CacheWriteSupersededError, isNativeWriteSuperseded } from './errors';
import type {
  AffectedOperationsListener,
  CacheChangeListener,
  CacheChangeOptions,
  CacheGenerationChange,
  CacheHost,
  CacheHydrateArgs,
  CacheReadArgs,
  CacheWriteArgs,
  EnqueueOptimisticMutationArgs,
  InitialMutationClaimArgs,
  InspectQueryArgs,
  InspectQueryVariantsArgs,
} from './types';

/** Keep in sync with `OPS_AFFECTED_EVENT` in graphql_cache_plugin. */
const OPS_AFFECTED_EVENT = 'graphql-cache://ops-affected';
/** Keep in sync with `CACHE_CHANGED_EVENT` in the native plugin. */
const CACHE_CHANGED_EVENT = 'graphql-cache://cache-changed';
// Published by the JS host after hydration, including on older native binaries,
// and by graphql_cache_plugin (`CACHE_HYDRATED_EVENT`) for streamed sync pages.
const CACHE_HYDRATED_EVENT = 'graphql-cache://cache-hydrated';
/** Keep in sync with `MUTATION_SETTLED_EVENT` in graphql_cache_plugin. */
const MUTATION_SETTLED_EVENT = 'graphql-cache://mutation-settled';
/** Keep in sync with `STORAGE_RESET_REQUIRED_EVENT` in graphql_cache_plugin. */
const STORAGE_RESET_REQUIRED_EVENT = 'graphql-cache://storage-reset-required';
const AUTHORITY_CHANGED_EVENT = 'graphql-cache://authority-changed';

/** Payload of the ops-affected event (graphql_cache_plugin `OpsAffectedEvent`). */
type OpsAffectedPayload = {
  authorityGeneration?: string;
  fieldChanges?: RecordFieldChange[];
  opIds: string[];
};

type CacheChangedPayload = {
  authorityGeneration?: string;
  revision: string;
  reset?: boolean;
} & CacheChangeHints;

// Older native binaries omit the advancement bit and still receive OTA JS.
import { createPeopleCache } from '../people/host';
import { PEOPLE_UNSUPPORTED } from '../people/protocol';

type NativeHydrationResult = HydrationResult & { revisionAdvanced?: boolean };
const PEOPLE_CONTEXT_COMMAND = 'graphql_cache_people_context';
const PEOPLE_SEARCH_COMMAND = 'graphql_cache_people_search';
const PEOPLE_REFERENCES_COMMAND = 'graphql_cache_people_resolve_references';
const PEOPLE_SQL_COMMAND = 'graphql_cache_people_read_sql';
const PEOPLE_UPDATE_COMMAND = 'graphql_cache_people_update';

export interface TauriHostOptions {
  scope: string;
  hotCapacity?: number;
  /**
   * Read and initialization timeout in ms (default 10s, matching worker-host).
   * Other commands keep running natively after a caller stops waiting, so they
   * wait for the engine's outcome instead of reporting a failure that may
   * already have committed.
   */
  requestTimeoutMs?: number;
  /** Reports an asynchronous durable-storage initialization failure. */
  onInitializationError?: (error: Error) => void;
}

const DEFAULT_REQUEST_TIMEOUT_MS = 10_000;
const ENTITY_FILTER_COMMAND = 'graphql_cache_entity_filter';
const ENTITY_FILTER_RESUME_COMMAND = 'graphql_cache_entity_filter_resume';
// The same read for pages that name a row shape; absent on older binaries.
const ENTITY_FILTER_ROWS_COMMAND = 'graphql_cache_entity_filter_rows';
/** The request for a binary without row shapes: the same view, selected records. */
function withoutRow(args: EntityFilterCacheArgs): EntityFilterCacheArgs {
  if (args.liveQuery?.row === undefined) return args;
  const { row: _row, ...liveQuery } = args.liveQuery;
  return { ...args, liveQuery };
}
// Match the engine view bound. Retention is only a request-size optimization.
export const LIVE_QUERY_CAPACITY = 256;
const WATCH_COMMAND = 'graphql_cache_watch';
const CALENDAR_RANGE_COMMAND = 'graphql_cache_calendar_range';
const CALENDAR_COMMIT_COMMAND = 'graphql_cache_calendar_commit';
const INSPECT_MUTATIONS_COMMAND = 'graphql_cache_inspect_mutations';
const SYNC_START_COMMAND = 'graphql_cache_sync_start';
const SYNC_STOP_COMMAND = 'graphql_cache_sync_stop';
const SYNC_FENCE_COMMAND = 'graphql_cache_sync_fence';
const SYNC_LANES_COMMAND = 'graphql_cache_sync_lanes';

const INIT_COMMAND = 'graphql_cache_init_with_schema';
const ABANDON_COMMAND = 'graphql_cache_abandon';

// The only commands a caller stops waiting for: a read falls back to the
// network, and a hung init would block every request. Tauri cannot cancel a
// command, so any other command still commits after its caller gives up.
const TIMED_COMMANDS: ReadonlySet<string> = new Set([
  INIT_COMMAND,
  INSPECT_MUTATIONS_COMMAND,
  'graphql_cache_current_authority',
  'graphql_cache_current_revision',
  'graphql_cache_current_storage_generation',
  'graphql_cache_read',
  WATCH_COMMAND,
  'graphql_cache_read_records_by_keys',
  'graphql_cache_search',
  ENTITY_FILTER_COMMAND,
  ENTITY_FILTER_ROWS_COMMAND,
  ENTITY_FILTER_RESUME_COMMAND,
  CALENDAR_RANGE_COMMAND,
  PEOPLE_CONTEXT_COMMAND,
  PEOPLE_SEARCH_COMMAND,
  'graphql_cache_inspect_query_variants',
  'graphql_cache_inspect_query',
]);

function returnsCachedContent(command: string): boolean {
  return (
    (TIMED_COMMANDS.has(command) &&
      command !== INIT_COMMAND &&
      command !== 'graphql_cache_current_authority') ||
    command === PEOPLE_SQL_COMMAND ||
    command === PEOPLE_REFERENCES_COMMAND ||
    command === 'graphql_cache_contact_snapshot'
  );
}

// A deadline timer running this late measured a stall of the page itself (an
// occluded or napping window, a long task): the engine's answer may already be
// queued behind it. Time out only after a window the page ran through on time.
const PAGE_STALL_MS = 1_000;
const IPC_TIMEOUT = 'graphql cache ipc timeout';

function initFailure(error: unknown): 'upgrade_required' | 'timeout' | 'error' {
  if (error instanceof NativeCacheUpgradeRequiredError)
    return 'upgrade_required';
  if (error instanceof Error && error.message.startsWith(IPC_TIMEOUT))
    return 'timeout';
  return 'error';
}

type RequestDeadlineState = { timedOut: boolean; pageStallMs: number };

function withRequestDeadline<T>(
  command: string,
  operation: Promise<T>,
  timeoutMs: number,
  state: RequestDeadlineState
): Promise<T> {
  let timer: ReturnType<typeof setTimeout> | undefined;
  const deadline = new Promise<never>((_, reject) => {
    const arm = () => {
      const due = performance.now() + timeoutMs;
      timer = setTimeout(() => {
        const late = performance.now() - due;
        if (late > PAGE_STALL_MS) {
          state.pageStallMs += late;
          arm();
          return;
        }
        state.timedOut = true;
        reject(new Error(`${IPC_TIMEOUT}: ${command}`));
      }, timeoutMs);
    };
    arm();
  });
  return Promise.race([operation, deadline]).finally(() => clearTimeout(timer));
}

const DRAFTS_NEED_UPDATE =
  'Update Macro to sync drafts saved on this device. Your queued drafts are preserved until the app is updated.';
const CACHE_NEEDS_UPDATE =
  'Update Macro to use the local cache on this device. Until the app is updated, drafts saved here do not sync, and queued drafts are preserved.';

/**
 * The installed native app is older than this OTA bundle and lacks a cache
 * command it needs. OTA updates cannot add Rust commands, so only an app
 * update helps; the bundle runs uncached until then.
 */
export class NativeCacheUpgradeRequiredError extends Error {
  constructor(message: string = DRAFTS_NEED_UPDATE) {
    super(message);
    this.name = 'NativeCacheUpgradeRequiredError';
  }
}

export function createTauriCacheHost(options: TauriHostOptions): CacheHost {
  const authorityObserver = createAuthorityObserver(options.scope);
  const clientId = crypto.randomUUID();
  const affectedSubscribers = new Set<AffectedOperationsListener>();
  const cacheChangeSubscribers = new Set<CacheChangeListener>();
  const hydrationSubscribers = new Set<CacheChangeListener>();
  const generationChangeSubscribers = new Set<
    (change: CacheGenerationChange) => void
  >();
  // A denial empties the owner's storage but keeps its queue: reads refill
  // the cache as after a reset, and queued writes keep their attempts.
  authorityObserver.onStorageCleared(() => {
    for (const cb of [...generationChangeSubscribers])
      cb({ storage: 'reset', queue: 'preserved' });
  });
  const settlementSubscribers = new Set<
    (settlement: MutationSettlement) => void
  >();
  const requestTimeoutMs =
    options.requestTimeoutMs ?? DEFAULT_REQUEST_TIMEOUT_MS;

  // TODO(native-full-release): Remove this flag and the missing-command fallback
  // once a full native/iOS release includes entity filtering AND older binaries
  // no longer receive these OTA bundles. OTA updates cannot add Rust commands.
  // Keep this per host so a new native binary is probed again after restarting.
  let entityFilterUnavailable = false;
  // Binaries before live-view row shapes send selected records instead.
  let entityFilterRowsUnavailable = false;
  // Binaries before incremental watches still serve full reads.
  let watchUnavailable = false;
  // An older native build has no sync fence; after its first refusal no edit
  // calls it again.
  let syncFenceUnavailable = false;
  let peopleUnavailable = false;
  let peopleSqlUnavailable = false;
  let contactSyncUnavailable = false;
  let referencesUnavailable = false;
  let scopedHydrationSupported: Promise<boolean> | undefined;
  // Native binaries before the calendar range index answer `unsupported`, so
  // the calendar keeps reading from the network until the app updates.
  let calendarUnavailable = false;
  const isMissingCommand = (error: unknown, command: string): boolean =>
    error instanceof Error && error.message === `Command ${command} not found`;

  // One live-view or plain entity-filter read through `command`, resuming a
  // registered view when the binary still holds it.
  const readEntityFilter = async (
    args: EntityFilterCacheArgs,
    command: 'graphql_cache_entity_filter' | 'graphql_cache_entity_filter_rows'
  ): Promise<EntityFilterCacheResult> => {
    const live = args.liveQuery;
    if (live?.release) liveQueries.delete(live.id);
    let registration:
      | { descriptor: string; registrationId?: string }
      | undefined;
    if (live && !live.release) {
      const descriptor = JSON.stringify({
        ...args,
        liveQuery: { ...live, since: undefined },
      });
      registration = liveQueries.get(live.id);
      if (registration?.descriptor !== descriptor)
        registration = { descriptor };
      liveQueries.delete(live.id);
      liveQueries.set(live.id, registration);
      if (liveQueries.size > LIVE_QUERY_CAPACITY) {
        const oldest = liveQueries.keys().next().value;
        if (oldest !== undefined) liveQueries.delete(oldest);
      }
      if (registration.registrationId) {
        const registered = registration;
        const registrationId = registered.registrationId;
        const update = await request<LiveQueryUpdate | null>(
          ENTITY_FILTER_RESUME_COMMAND,
          {
            id: live.id,
            registrationId,
            since: live.since,
          }
        );
        if (update !== null) return withLiveRowShape(update, live.row);
      }
    }
    const result = await request<EntityFilterCacheResult>(command, {
      request: args,
    });
    // A source change, release, reset or disposal may have happened in flight.
    if (
      live &&
      registration &&
      liveQueries.get(live.id) === registration &&
      result.kind === 'live-query'
    ) {
      registration.registrationId = result.registrationId;
    }
    return withLiveRowShape(result, live?.row);
  };

  // Revisions are monotonic within a native engine epoch, and continue past the
  // retired engine's revision on physical reset. This also gates repeated no-op
  // hydrations on older binaries without revisionAdvanced.
  let latestObservedRevision = 0n;
  // Revision installed by the most recent `cache-changed` reset; non-reset
  // events strictly below this boundary came from a retired pre-reset epoch.
  let resetBoundaryRevision: bigint | undefined;
  // Incremented on every `cache-changed` reset so in-flight hydration replies
  // from before a reset cannot move `latestObservedRevision` afterward.
  let resetEpoch = 0;
  function observeRevision(revision: CacheRevision, reset = false): boolean {
    const next = BigInt(revision);
    if (reset) {
      latestObservedRevision = next;
      return true;
    }
    if (next <= latestObservedRevision) return false;
    latestObservedRevision = next;
    return true;
  }

  // Only identical in-flight reads share a result. Any intervening command or
  // native notification is a barrier: never reuse a read across a write/reset.
  const pendingReads = new Map<string, Promise<ReadResult>>();
  let requestSequence = 0;
  const liveQueries = new Map<
    string,
    { descriptor: string; registrationId?: string }
  >();

  const pendingAffected = new Set<number>();
  let affectedTimer: ReturnType<typeof setTimeout> | undefined;

  function flushAffected() {
    clearTimeout(affectedTimer);
    affectedTimer = undefined;
    if (!pendingAffected.size) return;
    const keys = [...pendingAffected];
    pendingAffected.clear();
    for (const cb of affectedSubscribers) cb(keys);
  }

  async function request<T>(
    command: string,
    args: Record<string, unknown>
  ): Promise<T> {
    if ('generation' in args)
      args = {
        ...args,
        generation: args.generation ?? UNKNOWN_CACHE_GENERATION,
      };
    if (command !== 'graphql_cache_read') pendingReads.clear();
    // A sync run lasts as long as its stream (minutes): its own stream span
    // times it, so its call stays out of the perf class's latency numbers.
    const span = Telemetry.span(
      'graphql_cache.ipc.request',
      command === SYNC_START_COMMAND ? {} : { sampling: 'perf' }
    );
    span.setAttr('graphql_cache.ipc.command', command);
    const traceparent = span.traceparent();
    const wireArgs = traceparent ? { ...args, traceparent } : args;
    // A timed read carries an id, so the native side can drop it from the
    // engine's queue once this caller stops waiting (Tauri cannot cancel a
    // command). Binaries without the abandon command ignore the id.
    const requestId =
      TIMED_COMMANDS.has(command) && command !== INIT_COMMAND
        ? `${clientId}:${++requestSequence}`
        : undefined;
    const sentArgs = requestId ? { ...wireArgs, requestId } : wireArgs;
    const deadline = { timedOut: false, pageStallMs: 0 };
    const authorityGeneration = authorityObserver.snapshot()?.generation;
    try {
      const operation = span.run(() => invoke<T>(command, sentArgs));
      const value = await (TIMED_COMMANDS.has(command)
        ? withRequestDeadline(command, operation, requestTimeoutMs, deadline)
        : operation);
      if (
        returnsCachedContent(command) &&
        authorityGeneration !== authorityObserver.snapshot()?.generation
      )
        throw new StaleCacheAuthorityError();
      span.setAttr('graphql_cache.ipc.outcome', 'ok');
      return value;
    } catch (error) {
      const superseded = isNativeWriteSuperseded(error);
      span.setAttr(
        'graphql_cache.ipc.outcome',
        deadline.timedOut ? 'timeout' : superseded ? 'superseded' : 'error'
      );
      // Refused before writing anything; the caller fetches the query again.
      if (superseded) throw new CacheWriteSupersededError();
      // A marked read skips reading natively unless it had already started;
      // a native read span, where the command has one, records the skip;
      // this one records only the mark. Older binaries lack the command,
      // and the read then runs as before.
      if (deadline.timedOut && requestId) {
        fireAndForget(
          span.span('graphql_cache.ipc.abandon', async (abandon) => {
            let outcome: string;
            try {
              const running = await invoke<boolean>(ABANDON_COMMAND, {
                requestId,
              });
              outcome = running ? 'marked' : 'not_running';
            } catch {
              outcome = 'failed';
            }
            abandon.setAttr('graphql_cache.ipc.abandon.outcome', outcome);
          }),
          'graphql_cache.ipc.abandon'
        );
      }
      span.error(
        deadline.timedOut
          ? 'Native cache request timed out'
          : 'Native cache request failed'
      );
      // Native command errors cross the boundary as strings.
      throw cacheAuthorityError(error);
    } finally {
      if (deadline.pageStallMs > 0)
        span.setAttr(
          'graphql_cache.ipc.page_stall_ms',
          Math.round(deadline.pageStallMs)
        );
      span.end();
    }
  }

  async function currentAuthority() {
    const context = Telemetry.captureContext();
    const version = authorityObserver.version();
    const value = await request('graphql_cache_current_authority', {
      identity: options.scope,
      includeVisibilityRevision: true,
    });
    const observed = context.run(() =>
      authorityObserver.observeCurrent(value, version)
    );
    return observed;
  }

  let authorityListenerError: Error | undefined;
  const authorityListenerDeadline = { timedOut: false, pageStallMs: 0 };
  const installingAuthorityListener = listen<unknown>(
    AUTHORITY_CHANGED_EVENT,
    (event) => {
      const parsed = CacheAuthoritySchema.safeParse(event.payload);
      if (!parsed.success || parsed.data.identity !== options.scope) return;
      const previous = authorityObserver.snapshot();
      // Native broadcast events strip `visibilityRevision` so rolled-back `.strict()`
      // OTA bundles still parse them. Keep a revision already observed for this
      // exact generation and policy slot instead of regressing it to `undefined`.
      const incoming =
        parsed.data.visibilityRevision == null &&
        previous?.visibilityRevision != null &&
        previous.generation === parsed.data.generation &&
        previous.ready === parsed.data.ready &&
        previous.account === parsed.data.account &&
        previous.policy === parsed.data.policy
          ? {
              ...parsed.data,
              visibilityRevision: previous.visibilityRevision,
            }
          : parsed.data;
      authorityObserver.reset();
      // Publish the owner-issued generation before any async refresh so retained
      // query callbacks are fenced by the application's retirement epoch too.
      authorityObserver.observe(incoming);
      pendingReads.clear();
      liveQueries.clear();
      if (authorityClearedStorage(previous, incoming))
        for (const cb of [...generationChangeSubscribers])
          cb({ storage: 'reset', queue: 'preserved' });
      fireAndForget(currentAuthority(), 'graphql_cache.authority');
    }
  );
  const unlistenAuthority: Promise<UnlistenFn | undefined> =
    withRequestDeadline(
      AUTHORITY_CHANGED_EVENT,
      installingAuthorityListener,
      requestTimeoutMs,
      authorityListenerDeadline
    ).catch((error: unknown) => {
      authorityListenerError =
        error instanceof Error ? error : new Error(String(error));
      authorityObserver.reset();
      return undefined;
    });
  fireAndForget(
    installingAuthorityListener.then(
      (unlisten) => {
        if (authorityListenerDeadline.timedOut) return unlisten();
      },
      () => undefined
    ),
    'graphql-cache-host'
  );

  // Failure tolerated: reads/writes still work, only push-driven
  // re-execution is lost — same degradation as a broken worker port.
  const unlistenOps: Promise<UnlistenFn | undefined> =
    listen<OpsAffectedPayload>(OPS_AFFECTED_EVENT, (event) => {
      pendingReads.clear();

      const prefix = `${clientId}:`;
      const opKeys = event.payload.opIds
        .filter((id) => id.startsWith(prefix))
        .map((id) => Number(id.slice(prefix.length)))
        .filter((n) => Number.isFinite(n));
      if (opKeys.length === 0) return;
      if (
        event.payload.authorityGeneration !== undefined &&
        event.payload.authorityGeneration ===
          authorityObserver.snapshot()?.generation &&
        isRecordFieldChanges(event.payload.fieldChanges)
      ) {
        // Patches are ordered data, so deliver them immediately after earlier
        // invalidations. Only conservative reread notifications can coalesce.
        flushAffected();
        for (const cb of affectedSubscribers)
          cb(opKeys, event.payload.fieldChanges);
      } else {
        for (const key of opKeys) pendingAffected.add(key);
        affectedTimer ??= setTimeout(flushAffected, 0);
      }
    }).catch((error) => {
      console.warn('graphql cache ops-affected listener failed', error);
      return undefined;
    });
  const unlistenSettlements: Promise<UnlistenFn | undefined> =
    listen<MutationSettlement>(MUTATION_SETTLED_EVENT, (event) => {
      pendingReads.clear();
      flushAffected();
      for (const cb of settlementSubscribers) cb(event.payload);
    }).catch((error) => {
      console.warn('graphql cache mutation-settled listener failed', error);
      return undefined;
    });

  const resetRequiredEpochs = new Set<number>();
  async function listenForStorageReset(): Promise<UnlistenFn | undefined> {
    try {
      return await listen<NativeStorageResetRequired>(
        STORAGE_RESET_REQUIRED_EVENT,
        (event) => {
          const epoch = event.payload?.epoch;
          if (
            typeof epoch !== 'number' ||
            !Number.isSafeInteger(epoch) ||
            resetRequiredEpochs.has(epoch)
          ) {
            return;
          }
          resetRequiredEpochs.add(epoch);
          emitNativeStorageResetRequired(event.payload);
        }
      );
    } catch (error) {
      console.warn('graphql cache storage-reset listener failed', error);
      return undefined;
    }
  }
  const unlistenStorageReset = listenForStorageReset();

  const unlistenCacheChanges: Promise<UnlistenFn | undefined> =
    listen<CacheChangedPayload>(CACHE_CHANGED_EVENT, (event) => {
      const revision = parseCacheRevision(event.payload.revision);
      if (
        resetBoundaryRevision !== undefined &&
        BigInt(revision) < resetBoundaryRevision
      ) {
        return;
      }
      pendingReads.clear();
      flushAffected();
      observeRevision(revision, event.payload.reset === true);
      if (event.payload.reset) {
        resetEpoch += 1;
        resetBoundaryRevision = BigInt(revision);
        authorityObserver.reset();
        liveQueries.clear();
        for (const cb of generationChangeSubscribers)
          cb({ storage: 'reset', queue: 'reset' });
      }
      for (const cb of cacheChangeSubscribers) {
        if (
          event.payload.reset ||
          event.payload.authorityGeneration !==
            authorityObserver.snapshot()?.generation ||
          (event.payload.searchChangedBuckets === undefined &&
            event.payload.unchangedViews === undefined)
        )
          cb(revision);
        else
          cb(revision, {
            searchChangedBuckets: event.payload.searchChangedBuckets,
            unchangedViews: event.payload.unchangedViews,
          });
      }
    }).catch((error) => {
      console.warn('graphql cache change listener failed', error);
      return undefined;
    });

  async function listenForHydration(): Promise<UnlistenFn | undefined> {
    try {
      return await listen<CacheChangedPayload>(
        CACHE_HYDRATED_EVENT,
        (event) => {
          const revision = parseCacheRevision(event.payload.revision);
          if (
            resetBoundaryRevision !== undefined &&
            BigInt(revision) < resetBoundaryRevision
          ) {
            return;
          }
          const currentAuthority =
            event.payload.authorityGeneration !== undefined &&
            event.payload.authorityGeneration ===
              authorityObserver.snapshot()?.generation;
          pendingReads.clear();
          flushAffected();
          observeRevision(revision);
          for (const cb of hydrationSubscribers) {
            if (!currentAuthority) cb(revision);
            else
              cb(revision, {
                searchChangedBuckets: event.payload.searchChangedBuckets,
                unchangedViews: event.payload.unchangedViews,
              });
          }
        }
      );
    } catch (error) {
      console.warn('graphql cache hydration listener failed', error);
      return undefined;
    }
  }
  const unlistenHydration = listenForHydration();

  /**
   * Opening the native cache is the boundary a stalled launch is most often
   * blamed on, so it is always traced with its outcome, and its phase is
   * kept for the next launch to report.
   */
  async function initialize(): Promise<void> {
    perfMark('cache.native-open-start');
    await Telemetry.span('graphql_cache.native.init', async (span) => {
      const opened = await ResultAsync.fromPromise(
        openNative(span),
        (error: unknown) => error
      );
      if (opened.isErr()) {
        span.setAttr(
          'graphql_cache.native.init.outcome',
          initFailure(opened.error)
        );
        span.error('Native cache failed to open');
        perfMark('cache.native-open-failed');
        throw opened.error;
      }
      span.setAttr('graphql_cache.native.init.outcome', 'ok');
      perfMark('cache.native-open-ok');
    });
  }

  async function openNative(span: Span): Promise<void> {
    // Authority notifications fence replies already in flight. Without the
    // listener this host cannot safely publish cached content.
    await unlistenAuthority;
    if (authorityListenerError) throw authorityListenerError;
    const { default: schemaSdl } = await import(
      '../../../../../../static_assets/schema.graphql?raw'
    );
    // An app from before runtime SDL loading has no such command. Its own
    // `graphql_cache_init` would run its compiled-in schema, which can lack
    // fields this bundle reads, so the bundle stays uncached instead.
    let opened: NativeSchemaInit | null | undefined;
    try {
      opened = await span.run(() =>
        request<NativeSchemaInit | null | undefined>(INIT_COMMAND, {
          scope: options.scope,
          hotCapacity: options.hotCapacity,
          schemaSdl,
        })
      );
    } catch (error) {
      if (isMissingCommand(error, INIT_COMMAND)) {
        throw new NativeCacheUpgradeRequiredError(CACHE_NEEDS_UPDATE);
      }
      throw error;
    }
    // Null when another webview opened the cache first; binaries from
    // before the report resolve with nothing.
    span.setAttr('graphql_cache.native.init.opened_here', Boolean(opened));
    if (opened) {
      span.setAttr('graphql_cache.native.init.schema_change', opened.change);
      span.setAttr('graphql_cache.native.init.adopt_ms', opened.adoptMs);
      emitNativeSchemaInit(opened);
    }
    // Probe before any enqueue/claim. Older binaries silently ignore new
    // metadata arguments, so waiting until a draft fails would lose correlation.
    try {
      await span.run(currentAuthority);
    } catch (error) {
      if (isMissingCommand(error, 'graphql_cache_current_authority')) {
        throw new NativeCacheUpgradeRequiredError(CACHE_NEEDS_UPDATE);
      }
      throw error;
    }
  }
  const ready = initialize();
  let opened = false;
  let disposed = false;
  let stop = () => {};
  const stopped = new Promise<void>((resolve) => {
    stop = resolve;
  });
  // Settles either way (a failed native init never opens), or on dispose.
  const settled = Promise.race([
    ready.then(
      () => {
        opened = !disposed;
      },
      () => undefined
    ),
    stopped,
  ]);
  fireAndForget(
    (async () => {
      try {
        await ready;
      } catch (error) {
        options.onInitializationError?.(
          error instanceof Error ? error : new Error(String(error))
        );
      }
    })(),
    'graphql-cache-host'
  );

  async function publishHydration(
    revision: CacheRevision,
    advanced: boolean | undefined,
    searchChangedBuckets: string[] | undefined,
    authorityGeneration: string | undefined,
    unchangedViews?: string[],
    startedResetEpoch?: number
  ): Promise<void> {
    if (startedResetEpoch !== undefined && startedResetEpoch !== resetEpoch) {
      return;
    }
    const newlyObserved = observeRevision(parseCacheRevision(revision));
    if (advanced === false || !newlyObserved) return;
    try {
      await emit(CACHE_HYDRATED_EVENT, {
        revision,
        authorityGeneration,
        ...(unchangedViews !== undefined ? { unchangedViews } : {}),
        ...(searchChangedBuckets !== undefined ? { searchChangedBuckets } : {}),
      });
    } catch (error) {
      // Notification failure must not turn a committed write into a retry.
      console.warn('graphql cache hydration notification failed', error);
    }
  }

  const opId = (opKey: number) => `${clientId}:${opKey}`;

  // Sync starts waiting for the native cache, and starts sent and not yet
  // settled (`sync.start`, `sync.stop`).
  const unsentSyncStarts = new Set<AbortController>();
  const sentSyncStarts = new Set<object>();

  /** Stops the native sync run, if any; resolves once it has stopped, which
   * can take one page write. */
  async function stopNativeSync(): Promise<void> {
    try {
      await ready;
    } catch {
      // No native cache, so no run to stop.
      return;
    }
    try {
      await request<void>(SYNC_STOP_COMMAND, {});
    } catch (error) {
      // An older native build never started a run.
      if (!isMissingCommand(error, SYNC_STOP_COMMAND)) throw error;
    }
  }

  return {
    clientId,
    isReady: () => opened && !disposed,
    whenReady: () => settled,
    authority: {
      current: async () => {
        const context = Telemetry.captureContext();
        await ready;
        return context.run(currentAuthority);
      },
      snapshot: authorityObserver.snapshot,
      onChanged: authorityObserver.onChanged,
      transition(expected, policy, visibilityRevision) {
        return Telemetry.span('crm.access.owner.request', async (span) => {
          await ready;
          const version = authorityObserver.version();
          // The owner's event can update the observer before this reply lands.
          const previous = authorityObserver.snapshot();
          const result = await span.run(() =>
            request<AuthorityTransition>('graphql_cache_transition_authority', {
              identity: options.scope,
              expected,
              policy,
              visibilityRevision: visibilityRevision ?? null,
              includeVisibilityRevision: true,
            })
          );
          const previousGeneration = authorityObserver.snapshot()?.generation;
          span.run(() =>
            authorityObserver.observe(result.authority, version, 'transition')
          );
          if (previousGeneration !== result.authority.generation) {
            pendingReads.clear();
            liveQueries.clear();
          }
          span.setAttr('crm.access.changed', result.changed);
          span.setAttr(
            'crm.access.cleared',
            authorityClearedStorage(previous, result.authority)
          );
          // The owner's event, which starts the pages' retirement, carries no
          // trace context: the generation joins the two traces.
          span.setAttr('crm.access.generation', result.authority.generation);
          return result;
        });
      },
    },
    liveQueries: true,
    get liveQueryRows() {
      return !entityFilterRowsUnavailable;
    },
    people: createPeopleCache({
      async snapshot(args, traceparent) {
        await ready;
        if (contactSyncUnavailable) return { kind: 'unsupported' };
        try {
          return await request('graphql_cache_contact_snapshot', {
            request: args,
            traceparent,
          });
        } catch (error) {
          if (!isMissingCommand(error, 'graphql_cache_contact_snapshot'))
            throw error;
          contactSyncUnavailable = true;
          return { kind: 'unsupported' };
        }
      },
      async reconcile(args, traceparent, generation) {
        await ready;
        if (contactSyncUnavailable) return { kind: 'unsupported' };
        try {
          const result = await request<WriteResult>(
            'graphql_cache_contact_reconcile',
            { request: args, traceparent, generation }
          );
          return result.revision;
        } catch (error) {
          if (!isMissingCommand(error, 'graphql_cache_contact_reconcile'))
            throw error;
          contactSyncUnavailable = true;
          return { kind: 'unsupported' };
        }
      },
      async readSql(args, traceparent) {
        await ready;
        if (peopleSqlUnavailable) return { kind: 'unsupported' };
        try {
          return await request(PEOPLE_SQL_COMMAND, {
            request: args,
            traceparent,
          });
        } catch (error) {
          if (!isMissingCommand(error, PEOPLE_SQL_COMMAND)) throw error;
          peopleSqlUnavailable = true;
          return { kind: 'unsupported' };
        }
      },
      async resolveReferences(args, traceparent) {
        await ready;
        if (referencesUnavailable) return { kind: 'unsupported' };
        try {
          return await request(PEOPLE_REFERENCES_COMMAND, {
            request: args,
            traceparent,
          });
        } catch (error) {
          if (!isMissingCommand(error, PEOPLE_REFERENCES_COMMAND)) throw error;
          referencesUnavailable = true;
          return { kind: 'unsupported' };
        }
      },
      async context(scope, traceparent) {
        await ready;
        if (peopleUnavailable) return { kind: 'unsupported' };
        try {
          return await request(PEOPLE_CONTEXT_COMMAND, { scope, traceparent });
        } catch (error) {
          if (!isMissingCommand(error, PEOPLE_CONTEXT_COMMAND)) throw error;
          peopleUnavailable = true;
          return { kind: 'unsupported' };
        }
      },
      async search(args, traceparent) {
        await ready;
        if (peopleUnavailable) return { kind: 'unsupported' };
        try {
          return await request(PEOPLE_SEARCH_COMMAND, {
            request: args,
            traceparent,
          });
        } catch (error) {
          if (!isMissingCommand(error, PEOPLE_SEARCH_COMMAND)) throw error;
          peopleUnavailable = true;
          return { kind: 'unsupported' };
        }
      },
      async update(update, traceparent, generation) {
        await ready;
        if (peopleUnavailable) throw new Error(PEOPLE_UNSUPPORTED);
        const startedResetEpoch = resetEpoch;
        let result: WriteResult;
        try {
          result = await request<WriteResult>(PEOPLE_UPDATE_COMMAND, {
            update,
            traceparent,
            generation,
          });
        } catch (error) {
          if (!isMissingCommand(error, PEOPLE_UPDATE_COMMAND)) throw error;
          peopleUnavailable = true;
          throw new Error(PEOPLE_UNSUPPORTED);
        }
        await publishHydration(
          result.revision,
          result.revisionAdvanced,
          ['person'],
          generation,
          undefined,
          startedResetEpoch
        );
        return result.revision;
      },
    }),

    async currentRevision(): Promise<CacheRevision> {
      await ready;
      return parseCacheRevision(
        await request<string>('graphql_cache_current_revision', {})
      );
    },

    async currentStorageGeneration(): Promise<string> {
      await ready;
      return parseStorageGeneration(
        await request<string>('graphql_cache_current_storage_generation', {})
      );
    },

    async readQuery(args: CacheReadArgs): Promise<ReadResult> {
      await ready;
      const wireArgs = {
        opId: args.opKey === undefined ? undefined : opId(args.opKey),
        query: args.query,
        operationName: args.operationName,
        variables: args.variables,
        entityResolvers: args.entityResolvers,
      };
      const key = JSON.stringify([
        authorityObserver.snapshot()?.generation,
        wireArgs,
      ]);
      const pending = pendingReads.get(key);
      if (pending) return pending;
      const reading = request<ReadResult>('graphql_cache_read', wireArgs);
      pendingReads.set(key, reading);
      try {
        return await reading;
      } finally {
        if (pendingReads.get(key) === reading) pendingReads.delete(key);
      }
    },

    async watchQuery(args) {
      await ready;
      if (watchUnavailable) return { kind: 'unsupported' };
      try {
        return await request(WATCH_COMMAND, {
          opId: opId(args.opKey),
          query: args.query,
          operationName: args.operationName,
          variables: args.variables,
          entityResolvers: args.entityResolvers,
          since: args.since,
        });
      } catch (error) {
        if (!isMissingCommand(error, WATCH_COMMAND)) throw error;
        watchUnavailable = true;
        return { kind: 'unsupported' };
      }
    },

    async readRecordsByKeys(
      args: ReadRecordsByKeysArgs
    ): Promise<ReadRecordsByKeysResult> {
      const keys = validateRecordSelectionKeys(args.keys);
      await ready;
      if (keys.length === 0) {
        // Preserve a fresh revision fence without sending an unused fragment.
        const revision = parseCacheRevision(
          await request<string>('graphql_cache_current_revision', {})
        );
        return { revision, records: [] };
      }
      const result = await request<ReadRecordsByKeysResult>(
        'graphql_cache_read_records_by_keys',
        {
          document: args.document,
          fragmentName: args.fragmentName,
          keys,
        }
      );
      return { ...result, revision: parseCacheRevision(result.revision) };
    },

    async search(args: SearchCacheArgs): Promise<SearchCachePage> {
      const searchRequest = validateCacheSearchArgs(args);
      await ready;
      return await request<SearchCachePage>('graphql_cache_search', {
        request: searchRequest,
      });
    },

    async entityFilter(
      requested: EntityFilterCacheArgs
    ): Promise<EntityFilterCacheResult> {
      await ready;
      if (entityFilterUnavailable) return { kind: 'unsupported' };
      const shaped = requested.liveQuery?.row !== undefined;
      if (shaped && !entityFilterRowsUnavailable) {
        try {
          return await readEntityFilter(requested, ENTITY_FILTER_ROWS_COMMAND);
        } catch (error) {
          if (!isMissingCommand(error, ENTITY_FILTER_ROWS_COMMAND)) throw error;
          // Read selected records from here on: `liveQueryRows` turns false,
          // so the page shapes this reply and the ones after it.
          entityFilterRowsUnavailable = true;
        }
      }
      const args = withoutRow(requested);
      try {
        return await readEntityFilter(args, ENTITY_FILTER_COMMAND);
      } catch (error) {
        // Match Tauri's exact unknown-command response, not storage, validation,
        // ACL or timeout failures. Preserve the pre-OTA behavior on old binaries.
        if (!isMissingCommand(error, ENTITY_FILTER_COMMAND)) throw error;
        entityFilterUnavailable = true;
        return { kind: 'unsupported' };
      }
    },

    async calendarRange(
      args: CalendarRangeCacheArgs
    ): Promise<CalendarRangeCacheResult> {
      await ready;
      if (calendarUnavailable) return { kind: 'unsupported' };
      try {
        const result = await request<CalendarRangeCacheResult>(
          CALENDAR_RANGE_COMMAND,
          { request: args }
        );
        return result.kind === 'unsupported'
          ? result
          : { ...result, revision: parseCacheRevision(result.revision) };
      } catch (error) {
        if (!isMissingCommand(error, CALENDAR_RANGE_COMMAND)) throw error;
        calendarUnavailable = true;
        return { kind: 'unsupported' };
      }
    },

    async calendarCommit(
      args: CalendarCommitArgs,
      generation: string
    ): Promise<CalendarCommitCacheResult> {
      await ready;
      if (calendarUnavailable) return { kind: 'unsupported' };
      try {
        const result = await request<WriteResult>(CALENDAR_COMMIT_COMMAND, {
          commit: args,
          generation,
        });
        return {
          kind: 'committed',
          revision: parseCacheRevision(result.revision),
          changed: result.changed,
        };
      } catch (error) {
        if (!isMissingCommand(error, CALENDAR_COMMIT_COMMAND)) throw error;
        calendarUnavailable = true;
        return { kind: 'unsupported' };
      }
    },

    async writeQuery(args: CacheWriteArgs): Promise<WriteResult> {
      const context = Telemetry.captureContext();
      args = {
        ...args,
        generation: args.generation ?? UNKNOWN_CACHE_GENERATION,
      };
      await ready;
      return await context.run(() =>
        request<WriteResult>('graphql_cache_write', {
          originOpId: args.opKey === undefined ? undefined : opId(args.opKey),
          registration:
            args.registerDependencies && args.opKey !== undefined
              ? {
                  opId: opId(args.opKey),
                  entityResolvers: args.entityResolvers,
                }
              : undefined,
          query: args.query,
          operationName: args.operationName,
          variables: args.variables,
          data: args.data,
          generation: args.generation,
          identity: args.identity,
          // An older binary drops the key and keeps today's order.
          background: args.background,
        })
      );
    },

    async hydrateQuery(args: CacheHydrateArgs): Promise<HydrationResult> {
      args = {
        ...args,
        generation: args.generation ?? UNKNOWN_CACHE_GENERATION,
      };
      await ready;
      if (args.hydrationScope) {
        scopedHydrationSupported ??= request<SearchCachePage>(
          'graphql_cache_search',
          {
            request: {
              profile: 'quick-access-v1',
              buckets: ['person'],
              query: '',
              limit: 1,
              nowMs: 0,
            },
          }
        )
          .then((page) => (page.projectionVersion ?? 0) >= 5)
          .catch((error: unknown) => {
            scopedHydrationSupported = undefined;
            throw error;
          });
        if (!(await scopedHydrationSupported))
          throw new Error('Scoped cache hydration is unsupported');
      }
      const payload = {
        query: args.query,
        operationName: args.operationName,
        variables: args.variables,
        data: args.data,
        identity: args.identity,
      };
      const startedResetEpoch = resetEpoch;
      const result = args.hydrationScope
        ? await request<NativeHydrationResult>('graphql_cache_hydrate_scoped', {
            generation: args.generation,
            request: { ...payload, hydrationScope: args.hydrationScope },
          })
        : await request<NativeHydrationResult>('graphql_cache_hydrate', {
            ...payload,
            generation: args.generation,
          });
      await publishHydration(
        result.revision,
        result.revisionAdvanced,
        result.searchChangedBuckets,
        args.generation,
        result.unchangedViews,
        startedResetEpoch
      );
      return result;
    },

    async enqueueOptimisticMutation(
      args: EnqueueOptimisticMutationArgs,
      claim: InitialMutationClaimArgs
    ): Promise<EnqueueOptimisticMutationResult> {
      args = {
        ...args,
        generation: args.generation ?? UNKNOWN_CACHE_GENERATION,
      };
      await ready;
      return await request<EnqueueOptimisticMutationResult>(
        'graphql_cache_enqueue_optimistic_mutation',
        {
          originOpId: args.opKey === undefined ? undefined : opId(args.opKey),
          uuid: args.uuid,
          query: args.query,
          operationName: args.operationName,
          variables: args.variables,
          data: args.data,
          generation: args.generation,
          taskDependencyRecipe: args.taskDependencyRecipe,
          linkPatches: args.linkPatches,
          revalidations: args.revalidations,
          identityBindings: args.identityBindings,
          clientMetadata: args.clientMetadata,
          uncertainCalendarEventKeys: args.uncertainCalendarEventKeys,
          createdAtMs: claim.nowMs,
          owner: claim.owner,
          nowMs: claim.nowMs,
          leaseExpiresAtMs: claim.leaseExpiresAtMs,
        }
      );
    },

    async inspectQueryVariants(
      args: InspectQueryVariantsArgs
    ): Promise<CachedQueryVariantWire[]> {
      await ready;
      return await request<CachedQueryVariantWire[]>(
        'graphql_cache_inspect_query_variants',
        {
          query: args.query,
          operationName: args.operationName,
          path: args.path,
        }
      );
    },

    async inspectQuery(
      args: InspectQueryArgs
    ): Promise<CachedQueryInstanceWire[]> {
      await ready;
      return await request<CachedQueryInstanceWire[]>(
        'graphql_cache_inspect_query',
        {
          query: args.query,
          operationName: args.operationName,
          path: args.path,
          variableFilters: args.variableFilters,
        }
      );
    },

    async inspectMutations() {
      await ready;
      return await request<MutationInspection[]>(INSPECT_MUTATIONS_COMMAND, {});
    },
    async claimNextMutation(
      owner: string,
      nowMs: number,
      leaseExpiresAtMs: number
    ): Promise<ClaimedMutation | undefined> {
      await ready;
      return await request<ClaimedMutation | undefined>(
        'graphql_cache_claim_next_mutation',
        { owner, nowMs, leaseExpiresAtMs }
      );
    },

    async deferOptimisticWrite(
      transactionId: string,
      claim: MutationClaim,
      nextAttemptAtMs: number,
      error: string,
      serverFailure = false
    ): Promise<DeferOptimisticWriteResult> {
      await ready;
      return await request<DeferOptimisticWriteResult>(
        'graphql_cache_defer_optimistic_write',
        {
          transactionId,
          leaseOwner: claim.owner,
          leaseGeneration: claim.generation,
          nextAttemptAtMs,
          error,
          serverFailure,
        }
      );
    },

    async commitOptimisticWrite(
      transactionId: string,
      claim: MutationClaim,
      args: CacheWriteArgs
    ): Promise<CommitOptimisticWriteResult> {
      args = {
        ...args,
        generation: args.generation ?? UNKNOWN_CACHE_GENERATION,
      };
      await ready;
      return await request<CommitOptimisticWriteResult>(
        'graphql_cache_commit_optimistic_write',
        {
          transactionId,
          leaseOwner: claim.owner,
          leaseGeneration: claim.generation,
          query: args.query,
          operationName: args.operationName,
          variables: args.variables,
          data: args.data,
          generation: args.generation,
        }
      );
    },

    async rollbackOptimisticWrite(
      transactionId: string,
      claim: MutationClaim,
      error: string,
      errorCode?: string
    ): Promise<RollbackOptimisticWriteResult> {
      await ready;
      return await request<RollbackOptimisticWriteResult>(
        'graphql_cache_rollback_optimistic_write',
        {
          transactionId,
          leaseOwner: claim.owner,
          leaseGeneration: claim.generation,
          error,
          ...(errorCode === undefined ? {} : { errorCode }),
        }
      );
    },

    async invalidate(keys: string[]): Promise<AffectedOperationsResult> {
      // Removal carries no fetched content, so it needs no source stamp; the
      // observed generation only fences a transition already under way.
      const generation =
        authorityObserver.snapshot()?.generation ?? UNKNOWN_CACHE_GENERATION;
      await ready;
      const result = await request<AffectedOperationsResult>(
        'graphql_cache_invalidate',
        { keys, generation }
      );
      return { ...result, revision: parseCacheRevision(result.revision) };
    },

    async deleteRecords(
      keys: string[],
      authorityGeneration?: string
    ): Promise<AffectedOperationsResult> {
      const context = Telemetry.captureContext();
      authorityGeneration ??=
        authorityObserver.snapshot()?.generation ?? UNKNOWN_CACHE_GENERATION;
      await ready;
      const result = await context.run(() =>
        request<AffectedOperationsResult>('graphql_cache_delete_records', {
          keys,
          generation: authorityGeneration,
        })
      );
      return { ...result, revision: parseCacheRevision(result.revision) };
    },

    async teardown(opKey: number): Promise<void> {
      await ready;
      await request('graphql_cache_teardown', { opId: opId(opKey) });
    },

    async clear(): Promise<CacheRevision> {
      await ready;
      return parseCacheRevision(
        await request<string>('graphql_cache_clear', {})
      );
    },

    // The native plugin opens the stream and writes every page itself; this
    // webview only starts the run and reads its outcome. Pages arrive as
    // ordinary cache-change and hydration events.
    sync: {
      platform: 'native',
      async start(args: SyncStartArgs): Promise<SyncRunOutcome> {
        // A stop issued while this start waits for the native cache keeps it
        // from being sent: both would be sent at once, and a stop that
        // reached the plugin first would leave the run without an owner.
        const unsent = new AbortController();
        unsentSyncStarts.add(unsent);
        const sent = {};
        try {
          await ready;
          unsentSyncStarts.delete(unsent);
          if (unsent.signal.aborted)
            return { ok: false, failure: { kind: 'aborted' } };
          sentSyncStarts.add(sent);
          // A run lasts as long as its stream, so it has no IPC timeout.
          return await request<SyncRunOutcome>(SYNC_START_COMMAND, { args });
        } catch (error) {
          // An older native build has no sync; the app keeps its paged backfill.
          if (isMissingCommand(error, SYNC_START_COMMAND)) {
            return { ok: false, failure: { kind: 'unsupported' } };
          }
          // No initialized cache, or the IPC call failed. A native run that did
          // start would keep writing with nobody to read its outcome: stop it.
          // Its saved state resumes the next start.
          fireAndForget(stopNativeSync(), 'graphql-cache-sync-stop');
          return { ok: false, failure: { kind: 'aborted' } };
        } finally {
          unsentSyncStarts.delete(unsent);
          sentSyncStarts.delete(sent);
        }
      },

      async stop(): Promise<void> {
        for (const unsent of unsentSyncStarts) unsent.abort();
        unsentSyncStarts.clear();
        const sentBefore = [...sentSyncStarts];
        await stopNativeSync();
        // A start sent just before this stop can reach the plugin after it,
        // when the stop found no run. While such a start is unsettled, stop
        // once more: its run, registered by now, stops right after it began.
        // A run the first stop ended leaves nothing for the second to find.
        if (sentBefore.some((start) => sentSyncStarts.has(start)))
          await stopNativeSync();
      },

      async fence(keys: string[]): Promise<void> {
        if (syncFenceUnavailable) return;
        try {
          await ready;
          await request<void>(SYNC_FENCE_COMMAND, { keys });
        } catch (error) {
          // An older build without the command runs no streamed sync, and a
          // cache that cannot answer holds no run: either way no run can write
          // the records back.
          if (isMissingCommand(error, SYNC_FENCE_COMMAND))
            syncFenceUnavailable = true;
        }
      },

      // Invoked without `request`'s IPC span: the debug view polls it every
      // second, and nothing else reads it.
      async lanes(): Promise<SyncLaneState[] | undefined> {
        await ready;
        try {
          return await invoke<SyncLaneState[]>(SYNC_LANES_COMMAND);
        } catch (rejection) {
          // Tauri rejects with the command's error string, as `request` sees.
          const error = cacheAuthorityError(rejection);
          // A native build older than the read cannot report lane state.
          if (isMissingCommand(error, SYNC_LANES_COMMAND)) return undefined;
          throw error;
        }
      },
    },

    onOpsAffected(cb: AffectedOperationsListener): () => void {
      affectedSubscribers.add(cb);
      return () => affectedSubscribers.delete(cb);
    },

    onCacheChanged(
      cb: CacheChangeListener,
      options?: CacheChangeOptions
    ): () => void {
      cacheChangeSubscribers.add(cb);
      if (options?.includeHydration) hydrationSubscribers.add(cb);
      return () => {
        cacheChangeSubscribers.delete(cb);
        hydrationSubscribers.delete(cb);
      };
    },

    onCacheGenerationChanged(
      cb: (change: CacheGenerationChange) => void
    ): () => void {
      generationChangeSubscribers.add(cb);
      return () => generationChangeSubscribers.delete(cb);
    },

    onMutationSettled(
      cb: (settlement: MutationSettlement) => void
    ): () => void {
      settlementSubscribers.add(cb);
      return () => settlementSubscribers.delete(cb);
    },

    dispose() {
      disposed = true;
      stop();
      clearTimeout(affectedTimer);
      pendingAffected.clear();
      pendingReads.clear();
      liveQueries.clear();
      affectedSubscribers.clear();
      cacheChangeSubscribers.clear();
      hydrationSubscribers.clear();
      generationChangeSubscribers.clear();
      settlementSubscribers.clear();
      for (const unlisten of [
        unlistenOps,
        unlistenCacheChanges,
        unlistenHydration,
        unlistenSettlements,
        unlistenStorageReset,
        unlistenAuthority,
      ]) {
        // UnlistenFn returns the unlisten IPC promise despite its void type.
        fireAndForget(
          unlisten.then((fn) => fn?.()),
          'graphql-cache-host'
        );
      }
    },
  };
}
