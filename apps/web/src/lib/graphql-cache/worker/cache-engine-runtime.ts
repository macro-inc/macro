/// <reference lib="webworker" />

import { fireAndForget } from '@core/util/fireAndForget';
import * as Cause from 'effect/Cause';
import * as Effect from 'effect/Effect';
import * as Exit from 'effect/Exit';
import * as FiberSet from 'effect/FiberSet';
import * as Scope from 'effect/Scope';
import { match } from 'ts-pattern';
import type { CacheRequest, CacheResponse } from '../protocol';
import {
  type CacheTelemetryRecorderLike,
  describeCacheError,
  isolateCacheTelemetry,
} from '../telemetry';
import { workerCacheTelemetry } from '../telemetry-relay';
import { compiledEngineFromPage } from './compiled-engine';
import {
  CACHE_COORDINATOR_PROTOCOL_VERSION,
  type CacheQueueState,
  type CleanupToPageEnvelope,
  type CoordinatorToEngineEnvelope,
  type EngineFatalCode,
  type EngineOpenOutcome,
  type EngineToCoordinatorEnvelope,
  isCachePush,
  isCacheResponse,
  type PageToCleanupEnvelope,
  type PageToEngineEnvelope,
  validateCoordinatorToEngineEnvelope,
  validatePageToCleanupEnvelope,
  validatePageToEngineEnvelope,
} from './coordinator-protocol';
import {
  createEffectWorkerRunnerTransport,
  type EffectWorkerRunnerTransport,
} from './effect-worker-transport';
import {
  listOpfsRootNames,
  removeStaleCacheDatabases,
  type StaleDatabaseCleanupTally,
  staleCacheDatabaseIdentities,
} from './stale-databases';
import { OWNER_LOCK_RETRY_DELAYS_MS } from './startup';
import {
  type CacheStorageIoTotals,
  type CacheWasmModule,
  cacheWasmLinearMemoryBytes,
  cacheWasmStorageIoTotals,
  loadCacheWasm,
  setCompiledEngineExchange,
  storageIoFields,
} from './wasm-module';
import { CacheWorkerCore, type CacheWorkerCoreOptions } from './worker-core';

export type CacheEngineRuntimeEvent =
  | { kind: 'activation-started'; activation: PageToEngineEnvelope }
  | {
      kind: 'request-admitted';
      activation: PageToEngineEnvelope;
      request: CacheRequest;
    }
  | {
      kind: 'owner-lock-busy';
      activation: PageToEngineEnvelope;
      attempt: number;
    }
  | { kind: 'ready'; activation: PageToEngineEnvelope }
  | { kind: 'drained'; activation: PageToEngineEnvelope }
  | {
      kind: 'fatal';
      activation: PageToEngineEnvelope;
      reason: string;
      fatalCode: EngineFatalCode;
    };

export interface CacheEngineRuntimeHooks {
  beforeRequest?: (
    request: CacheRequest,
    activation: PageToEngineEnvelope
  ) => void | Promise<void>;
  onEvent?: (event: CacheEngineRuntimeEvent) => void;
}

interface CacheWorkerCoreLike {
  prepare?(): Promise<void>;
  addPort(port: { postMessage(message: unknown): void }): void;
  handleRequest(
    port: { postMessage(message: unknown): void },
    request: CacheRequest
  ): Promise<void>;
  drain(): Promise<void>;
  /** Ends a streamed sync run, whose request otherwise outlasts the drain. */
  abortSync?(): void;
  recordCachedQueueDiagnostics?(): void;
  queueLossTold?(): Promise<void>;
}

interface DedicatedWorkerScopeLike {
  onmessage: ((event: MessageEvent<unknown>) => void) | null;
  close(): void;
}

export interface CacheEngineRuntimeOptions {
  scope?: DedicatedWorkerScopeLike;
  hooks?: CacheEngineRuntimeHooks;
  createCore?: (options: CacheWorkerCoreOptions) => CacheWorkerCoreLike;
  findOwnerLock?: (ownerLockName: string) => Promise<LockInfo | undefined>;
  telemetry?: CacheTelemetryRecorderLike;
  /** Injectable clock/memory source for throttling tests. */
  now?: () => number;
  sleep?: (delayMs: number) => Promise<void>;
  loadWasm?: () => Promise<CacheWasmModule>;
  listOpfsRootNames?: () => Promise<string[]>;
  readLinearMemoryBytes?: () => number;
  /** The engine's COMMIT and storage I/O totals, reported with memory. */
  readStorageIoTotals?: () => CacheStorageIoTotals | undefined;
  memoryTelemetryIntervalMs?: number;
}

const withVersion = <
  T extends { coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION },
>(
  value: T extends unknown ? Omit<T, 'coordinatorVersion'> : never
): T =>
  ({
    coordinatorVersion: CACHE_COORDINATOR_PROTOCOL_VERSION,
    ...value,
  }) as unknown as T;

const errorMessage = (error: unknown): string =>
  error instanceof Error ? error.message : String(error);

const sleep = (delayMs: number): Promise<void> =>
  new Promise((resolve) => {
    setTimeout(resolve, delayMs);
  });

async function initializeCore(
  core: CacheWorkerCoreLike,
  activation: PageToEngineEnvelope
): Promise<void> {
  let response: CacheResponse | undefined;
  await core.handleRequest(
    {
      postMessage(message: unknown) {
        if (isCacheResponse(message)) response = message;
      },
    },
    {
      id: 0,
      kind: 'init',
      scope: activation.scope,
      hotCapacity: activation.hotCapacity,
    }
  );
  if (!response || !response.ok) {
    throw new Error(
      response && !response.ok
        ? response.error
        : 'cache engine initialization returned no response'
    );
  }
}

async function findHeldOwnerLock(
  ownerLockName: string
): Promise<LockInfo | undefined> {
  const snapshot = await navigator.locks.query();
  return snapshot.held?.find(
    (lock) => lock.name === ownerLockName && lock.mode === 'exclusive'
  );
}

async function activate(
  activation: PageToEngineEnvelope,
  directPort: MessagePort,
  workerScope: DedicatedWorkerScopeLike,
  options: CacheEngineRuntimeOptions
): Promise<void> {
  const hooks = options.hooks;
  const telemetry = isolateCacheTelemetry(
    options.telemetry ?? workerCacheTelemetry()
  );
  const now =
    options.now ?? (() => globalThis.performance?.now() ?? Date.now());
  const activationStartedAt = now();
  const readLinearMemoryBytes =
    options.readLinearMemoryBytes ?? cacheWasmLinearMemoryBytes;
  const memoryTelemetryIntervalMs = options.memoryTelemetryIntervalMs ?? 60_000;
  let lastMemoryTelemetryAt = Number.NEGATIVE_INFINITY;
  let linearMemoryHighWaterBytes = 0;
  const readStorageIoTotals =
    options.readStorageIoTotals ?? cacheWasmStorageIoTotals;
  let reportedStorageIo: CacheStorageIoTotals | undefined;
  // What the engine committed, wrote and flushed since the last report, so a
  // session's reports add up to its totals: flushes per COMMIT, and how much
  // of the COMMIT time the flushes took.
  const recordStorageIo = (): void => {
    try {
      const totals = readStorageIoTotals();
      if (!totals) return;
      const previous = reportedStorageIo;
      reportedStorageIo = totals;
      const since = (key: keyof CacheStorageIoTotals): number =>
        totals[key] - (previous?.[key] ?? 0);
      if (
        since('commits') <= 0 &&
        since('writes') <= 0 &&
        since('flushes') <= 0
      ) {
        return;
      }
      telemetry.record({
        name: 'graphql_cache.storage_io',
        operationCategory: 'storage',
        outcome: 'success',
        commits: since('commits'),
        commitMs: since('commitMs'),
        ...storageIoFields({
          writes: since('writes'),
          writeBytes: since('writeBytes'),
          writeMs: since('writeMs'),
          flushes: since('flushes'),
          flushMs: since('flushMs'),
        }),
      });
    } catch {
      // A build without the totals only drops this observation.
    }
  };
  const recordLinearMemory = (force: boolean): void => {
    const observedAt = now();
    if (
      !force &&
      observedAt - lastMemoryTelemetryAt < memoryTelemetryIntervalMs
    ) {
      return;
    }
    try {
      const bytes = readLinearMemoryBytes();
      linearMemoryHighWaterBytes = Math.max(linearMemoryHighWaterBytes, bytes);
      lastMemoryTelemetryAt = observedAt;
      telemetry.record({
        name: 'graphql_cache.linear_memory',
        operationCategory: 'storage',
        outcome: 'success',
        bytes,
        highWaterBytes: linearMemoryHighWaterBytes,
      });
    } catch {
      // A missing memory export only drops this observation.
    }
    recordStorageIo();
  };
  const emitEvent = (event: CacheEngineRuntimeEvent): void => {
    try {
      hooks?.onEvent?.(event);
    } catch {
      // Observation hooks are never part of the ownership protocol.
    }
  };
  emitEvent({ kind: 'activation-started', activation });
  let failed = false;
  let ownerLockAcquired = false;
  // Set when retries for a busy owner lock ran out; storage stayed untouched.
  let ownerLockGaveUp = false;
  // Set when opening outwaited database files another context kept open.
  let storageBusy = false;
  let openGranted = false;
  let resolveOpen!: () => void;
  const openPermission = new Promise<void>((resolve) => {
    resolveOpen = resolve;
  });
  let initializationOpenOutcome: EngineOpenOutcome =
    activation.databaseAction === 'wipe-before-open'
      ? 'reset-storage-uncertain'
      : 'opened-existing';
  let initializationQueue: CacheQueueState =
    activation.databaseAction === 'wipe-before-open' ? 'reset' : 'preserved';
  let lossToTell = false;
  // A coordinator sends these only to an engine whose `engine-ready` it took.
  const coordinatorTookReady = async (): Promise<void> => {
    if (!lossToTell) return;
    lossToTell = false;
    try {
      await core.queueLossTold?.();
    } catch (error) {
      // What keeps the side file open may be gone by the next one.
      lossToTell = true;
      throw error;
    }
  };
  let draining = false;
  // Keep every admitted handler and graceful drain in one explicit scope.
  // Abrupt owner loss still relies on DedicatedWorker termination; graceful
  // retirement closes this scope only after all admission fibers are empty.
  const lifecycleScope = Effect.runSync(Scope.make());
  const admissions = Effect.runSync(
    Scope.provide(lifecycleScope)(FiberSet.make<void, never>())
  );
  const lifecycleFibers = Effect.runSync(
    Scope.provide(lifecycleScope)(FiberSet.make<void, never>())
  );
  const runAdmission = Effect.runSync(FiberSet.runtime(admissions)());
  const runLifecycle = Effect.runSync(FiberSet.runtime(lifecycleFibers)());
  let closeLifecyclePromise: Promise<void> | undefined;
  const closeLifecycle = (): Promise<void> => {
    closeLifecyclePromise ??= Effect.runPromise(
      Scope.close(lifecycleScope, Exit.void)
    );
    return closeLifecyclePromise;
  };
  let runnerFailed = false;
  let runner!: EffectWorkerRunnerTransport<EngineToCoordinatorEnvelope>;
  const post = (message: EngineToCoordinatorEnvelope): void => {
    try {
      Effect.runSync(runner.send(0, message));
    } catch (error) {
      if (runnerFailed || runner.isClosed()) return;
      throw error;
    }
  };
  const fatal = (
    reason: string,
    fatalCode: EngineFatalCode = 'runtime-failure'
  ): void => {
    if (failed) return;
    failed = true;
    resolveOpen();
    emitEvent({ kind: 'fatal', activation, reason, fatalCode });
    if (runnerFailed) return;
    post(
      withVersion<EngineToCoordinatorEnvelope>({
        kind: 'engine-fatal',
        tabId: activation.tabId,
        ownerEpoch: activation.ownerEpoch,
        reason,
        fatalCode,
      })
    );
  };

  const createCore =
    options.createCore ??
    ((coreOptions: CacheWorkerCoreOptions) => new CacheWorkerCore(coreOptions));
  const core = createCore({
    recoveryOpen: activation.databaseAction === 'wipe-before-open',
    // WASM holds the owner lock but has not touched OPFS yet. The coordinator
    // records that this epoch may change storage before granting the open.
    onOwnerLockAcquired: async () => {
      if (failed || draining || ownerLockAcquired) {
        throw new Error('cache engine was not waiting for a storage grant');
      }
      ownerLockAcquired = true;
      post(
        withVersion<EngineToCoordinatorEnvelope>({
          kind: 'owner-lock-acquired',
          tabId: activation.tabId,
          ownerEpoch: activation.ownerEpoch,
        })
      );
      await openPermission;
      if (failed || !openGranted)
        throw new Error('cache engine ended before its storage grant');
    },
    // Never queue for the lock. The coordinator decides from these reports
    // whether another build holds it and may end this activation early.
    onOwnerLockBusy: async (attempt) => {
      if (failed) throw new Error('cache engine failed while waiting to open');
      emitEvent({ kind: 'owner-lock-busy', activation, attempt });
      post(
        withVersion<EngineToCoordinatorEnvelope>({
          kind: 'owner-lock-busy',
          tabId: activation.tabId,
          ownerEpoch: activation.ownerEpoch,
        })
      );
      const delayMs = OWNER_LOCK_RETRY_DELAYS_MS[attempt - 1];
      if (delayMs === undefined) {
        ownerLockGaveUp = true;
        throw new Error('cache database owner lock stayed unavailable');
      }
      await (options.sleep ?? sleep)(delayMs);
      if (failed || draining)
        throw new Error('cache engine ended while waiting to open');
    },
    onStorageResetRequired: () => {
      fatal('cache storage requested physical reset', 'storage-reset-required');
    },
    onStorageBusy: () => {
      storageBusy = true;
    },
    onInitializationOutcome: (outcome, queue) => {
      initializationOpenOutcome = outcome;
      initializationQueue = queue;
    },
    telemetry,
  });
  const enginePort = {
    postMessage(message: unknown): void {
      if (isCacheResponse(message)) {
        if (!message.ok && message.errorCode !== undefined) {
          fatal('CacheWorkerCore emitted a coordinator-only cache error code');
          return;
        }
        post(
          withVersion<EngineToCoordinatorEnvelope>({
            kind: 'engine-response',
            ownerEpoch: activation.ownerEpoch,
            routeId: message.id,
            response: message,
          })
        );
        return;
      }
      if (isCachePush(message)) {
        post(
          withVersion<EngineToCoordinatorEnvelope>({
            kind: 'engine-push',
            ownerEpoch: activation.ownerEpoch,
            push: message,
          })
        );
        return;
      }
      fatal('CacheWorkerCore emitted an invalid cache message');
    },
  };

  const admitRequest = (request: CacheRequest): void => {
    emitEvent({ kind: 'request-admitted', activation, request });
    runAdmission(
      Effect.promise(async () => {
        await hooks?.beforeRequest?.(request, activation);
        if (!failed) await core.handleRequest(enginePort, request);
      }).pipe(
        Effect.catchCause((cause) =>
          Effect.sync(() => {
            fatal(
              `engine request admission failed: ${errorMessage(Cause.squash(cause))}`
            );
          })
        )
      )
    );
  };

  runner = createEffectWorkerRunnerTransport<
    CoordinatorToEngineEnvelope,
    EngineToCoordinatorEnvelope
  >({
    endpoint: directPort,
    onMessage: (_portId, rawMessage) => {
      const parsed = validateCoordinatorToEngineEnvelope(rawMessage);
      if (!parsed.ok) {
        fatal(`invalid coordinator envelope: ${parsed.error}`);
        return;
      }
      const message: CoordinatorToEngineEnvelope = parsed.value;
      if (failed) return;
      if (message.ownerEpoch !== activation.ownerEpoch) {
        fatal('coordinator envelope owner epoch does not match activation');
        return;
      }
      match(message)
        .with({ kind: 'open-engine' }, () => {
          if (draining) return;
          if (!ownerLockAcquired || openGranted) {
            fatal('unexpected database-open grant');
            return;
          }
          openGranted = true;
          resolveOpen();
        })
        .with({ kind: 'engine-request' }, ({ request }) => {
          if (draining) {
            fatal('coordinator routed a request after drain began');
            return;
          }
          fireAndForget(
            coordinatorTookReady(),
            'graphql_cache.queue_loss_told'
          );
          admitRequest(request);
        })
        .with({ kind: 'drain-engine' }, () => {
          if (draining) return;
          draining = true;
          // Admissions drain before the core does; a sync run would hold them.
          core.abortSync?.();
          // A coordinator that ended grants nothing any more.
          resolveOpen();
          const drainFiber = runLifecycle(
            Effect.gen(function* () {
              yield* FiberSet.awaitEmpty(admissions);
              yield* Effect.promise(() => Promise.resolve(core.drain()));
              recordLinearMemory(true);
              emitEvent({ kind: 'drained', activation });
              telemetry.flush();
              post(
                withVersion<EngineToCoordinatorEnvelope>({
                  kind: 'engine-drained',
                  tabId: activation.tabId,
                  ownerEpoch: activation.ownerEpoch,
                })
              );
              yield* runner.close();
              workerScope.close();
            }).pipe(
              Effect.catchCause((cause) =>
                Effect.sync(() => {
                  fatal(
                    `engine drain failed: ${errorMessage(Cause.squash(cause))}`
                  );
                })
              )
            )
          );
          drainFiber.addObserver(() => {
            void closeLifecycle().catch(() => undefined);
          });
        })
        .with({ kind: 'heartbeat' }, ({ heartbeatId }) => {
          fireAndForget(
            coordinatorTookReady(),
            'graphql_cache.queue_loss_told'
          );
          recordLinearMemory(false);
          core.recordCachedQueueDiagnostics?.();
          post(
            withVersion<EngineToCoordinatorEnvelope>({
              kind: 'heartbeat-ack',
              ownerEpoch: activation.ownerEpoch,
              heartbeatId,
            })
          );
        })
        .exhaustive((unknown) =>
          console.warn('cache engine: unknown coordinator envelope', unknown)
        );
    },
    onError: (error) => {
      runnerFailed = true;
      fatal(`coordinator Effect runner failed: ${error.message}`);
    },
  });
  Effect.runSync(
    Scope.addFinalizer(
      lifecycleScope,
      runner.close().pipe(Effect.catchCause(() => Effect.void))
    )
  );

  try {
    await core.prepare?.();
    if (failed) return;
    post(
      withVersion<EngineToCoordinatorEnvelope>({
        kind: 'engine-assets-ready',
        tabId: activation.tabId,
        ownerEpoch: activation.ownerEpoch,
      })
    );
    // Opening first takes the database owner lock, retrying briefly while
    // another context holds it. Storage is touched only after `open-engine`.
    await initializeCore(core, activation);
    if (failed) return;
    const findOwnerLock = options.findOwnerLock ?? findHeldOwnerLock;
    const ownerLock = await findOwnerLock(activation.ownerLockName);
    if (!ownerLock) {
      throw new Error('cache engine does not hold its physical owner Web Lock');
    }
    core.addPort(enginePort);
    recordLinearMemory(true);
    post(
      withVersion<EngineToCoordinatorEnvelope>({
        kind: 'engine-ready',
        tabId: activation.tabId,
        ownerEpoch: activation.ownerEpoch,
        ownerLockName: activation.ownerLockName,
        ownerLockHeld: true,
        ownerLockClientId: ownerLock.clientId,
        databaseActionProof: initializationOpenOutcome.startsWith('reset-')
          ? 'wiped-before-open'
          : 'opened-existing',
        openOutcome: initializationOpenOutcome,
        queue: initializationQueue,
      })
    );
    lossToTell = initializationQueue === 'reset';
    emitEvent({ kind: 'ready', activation });
    telemetry.record({
      name: 'graphql_cache.db_ready',
      operationCategory: 'initialization',
      outcome: 'success',
      errorCode: 'none',
      durationMs: now() - activationStartedAt,
    });
  } catch (error) {
    telemetry.record({
      name: 'graphql_cache.db_ready',
      operationCategory: 'initialization',
      outcome: 'error',
      ...describeCacheError(error),
      durationMs: now() - activationStartedAt,
    });
    telemetry.flush();
    // The drain ends this worker once the open has unwound.
    if (!failed && draining && !openGranted) return;
    // A fatal report already ended this activation; the open only unwound.
    if (!failed) {
      post(
        ownerLockGaveUp
          ? withVersion<EngineToCoordinatorEnvelope>({
              kind: 'owner-lock-unavailable',
              tabId: activation.tabId,
              ownerEpoch: activation.ownerEpoch,
            })
          : withVersion<EngineToCoordinatorEnvelope>({
              kind: 'activation-failed',
              tabId: activation.tabId,
              ownerEpoch: activation.ownerEpoch,
              reason: errorMessage(error),
              failureCode: storageBusy
                ? 'storage-busy'
                : activation.databaseAction === 'wipe-before-open'
                  ? 'recovery-open-failed'
                  : 'initialization-failed',
            })
      );
    }
    await closeLifecycle();
  }
}

/** Deletes this scope's stale databases in a worker used for nothing else,
 * because a file Turso cannot read can poison the worker's OPFS registry. */
async function removeStaleDatabases(
  request: PageToCleanupEnvelope,
  port: MessagePort,
  workerScope: DedicatedWorkerScopeLike,
  options: CacheEngineRuntimeOptions
): Promise<void> {
  const failed: StaleDatabaseCleanupTally = {
    removed: 0,
    inUse: 0,
    keptWithQueuedMutations: 0,
    failed: true,
  };
  let tally = failed;
  try {
    const wasm = await (options.loadWasm ?? loadCacheWasm)();
    const removeOne = wasm.removeStaleCacheDatabase;
    if (removeOne) {
      const identities = staleCacheDatabaseIdentities(
        request.scope,
        await (options.listOpfsRootNames ?? listOpfsRootNames)()
      );
      tally = await removeStaleCacheDatabases(identities, (identity) =>
        removeOne(request.scope, identity)
      );
    }
  } catch {
    tally = failed;
  }
  try {
    port.postMessage(
      withVersion<CleanupToPageEnvelope>({
        kind: 'stale-databases-removed',
        ...tally,
      })
    );
  } finally {
    port.close();
    workerScope.close();
  }
}

// The dedicated worker has no app Telemetry; its console is the error channel.
function reportEngineTaskFailure(error: unknown): void {
  console.error('[graphql-cache] cache engine task failed', error);
}

/** Installs the production dedicated-worker transport around CacheWorkerCore. */
export function installCacheEngineWorker(
  options: CacheEngineRuntimeOptions = {}
): void {
  const workerScope =
    options.scope ?? (self as unknown as DedicatedWorkerScopeLike);
  let activated = false;
  workerScope.onmessage = (event: MessageEvent<unknown>) => {
    // The page may add a second port to exchange the compiled engine on.
    const [directPort, compiledEnginePort] = event.ports;
    if (event.ports.length > 2 || !directPort || activated) {
      for (const port of event.ports) port.close();
      return;
    }
    const cleanup = validatePageToCleanupEnvelope(event.data);
    if (cleanup.ok) {
      compiledEnginePort?.close();
      activated = true;
      removeStaleDatabases(
        cleanup.value,
        directPort,
        workerScope,
        options
      ).catch(reportEngineTaskFailure);
      return;
    }
    const parsed = validatePageToEngineEnvelope(event.data);
    if (!parsed.ok) {
      directPort.close();
      compiledEnginePort?.close();
      return;
    }
    activated = true;
    if (compiledEnginePort) {
      setCompiledEngineExchange(compiledEngineFromPage(compiledEnginePort));
    }
    activate(parsed.value, directPort, workerScope, options).catch(
      reportEngineTaskFailure
    );
  };
}
