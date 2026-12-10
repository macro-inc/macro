import { fireAndForget } from '@core/util/fireAndForget';
import * as Effect from 'effect/Effect';
import { APP_BUILD_TIME } from '../app-build';
import type { CacheRequest, WorkerMessage } from '../protocol';
import {
  type CacheTelemetryEventName,
  type CacheTelemetryObservation,
  type CacheTelemetryRecorderLike,
  type CacheUnavailableReason,
  describeCacheError,
  isolateCacheTelemetry,
} from '../telemetry';
import {
  type CompiledEngine,
  dropPrefetchedCompiledEngine,
  offerCompiledEngine,
  prefetchCompiledEngine,
} from './compiled-engine';
import {
  CACHE_COORDINATOR_PROTOCOL_VERSION,
  type CacheQueueState,
  type CacheReadState,
  type CleanupToPageEnvelope,
  type CoordinatorIdentity,
  type CoordinatorToTabEnvelope,
  coordinatorWorkerName,
  ENGINE_STARTUP_PHASES,
  type EngineOpenOutcome,
  isCacheRequest,
  type PageToCleanupEnvelope,
  type PageToEngineEnvelope,
  type TabToCoordinatorEnvelope,
  tabLivenessLockName,
  validateCleanupToPageEnvelope,
  validateCoordinatorToTabEnvelope,
} from './coordinator-protocol';
import {
  createEffectWorkerTransport,
  type EffectWorkerTransport,
  WorkerRestartedError,
} from './effect-worker-transport';
import {
  listOpfsRootNames,
  staleCacheDatabaseIdentities,
} from './stale-databases';
import { compileCacheWasm } from './wasm-compile';

export interface SharedWorkerLike {
  readonly port: MessagePort;
  onerror?: ((this: AbstractWorker, event: ErrorEvent) => unknown) | null;
}

export interface DedicatedWorkerLike {
  onerror: ((this: AbstractWorker, event: ErrorEvent) => unknown) | null;
  onmessageerror: ((this: Worker, event: MessageEvent) => unknown) | null;
  postMessage(message: unknown, transfer: Transferable[]): void;
  terminate(): void;
}

export interface CacheCoordinatorPageAdapterOptions {
  scope: string;
  hotCapacity?: number;
  tabId?: string;
  visibility?: Pick<Document, 'visibilityState'> &
    Pick<EventTarget, 'addEventListener' | 'removeEventListener'>;
  onCacheReadAvailabilityChanged?: (state: CacheReadState) => void;
  createSharedWorker?: (scope: string, generation: number) => SharedWorkerLike;
  /** The generation of the coordinator to connect to. Defaults to 0. */
  coordinatorGeneration?: () => Promise<number>;
  createDedicatedWorker?: (
    scope: string,
    ownerEpoch: number
  ) => DedicatedWorkerLike;
  lockManager?: Pick<LockManager, 'request'>;
  onEngineReplaced?: (
    ownerEpoch: number,
    openOutcome: EngineOpenOutcome,
    queue: CacheQueueState
  ) => void;
  onStartupProgress?: (
    progress: Extract<CoordinatorToTabEnvelope, { kind: 'engine-startup' }>
  ) => void;
  /** The coordinator answered a `ping`. */
  onPong?: () => void;
  onOwnerChanged?: (ownerEpoch: number | undefined) => void;
  /** Nothing can open the database for now. A later engine ends that. */
  onCacheUnavailable?: (
    reason: string,
    unavailableReason: CacheUnavailableReason
  ) => void;
  /** A newer app build took the database over; this page should reload. */
  onCacheSuperseded?: (reason: string) => void;
  /** When this page's app build was made, in ms since the epoch. Defaults to
   * the bundler's stamp; a newer build takes the database over. */
  buildTime?: number;
  /** Disposable worker, running the engine script, that deletes stale databases. */
  createCleanupWorker?: (scope: string) => DedicatedWorkerLike;
  listOpfsRootNames?: () => Promise<string[]>;
  cleanupTimeoutMs?: number;
  onWorkerCreated?: (worker: DedicatedWorkerLike, ownerEpoch: number) => void;
  onWorkerTerminated?: (ownerEpoch: number, reason: string) => void;
  /** Advisory coordinator diagnostic after successful registration. */
  onProtocolError?: (error: Error) => void;
  /** Fatal SharedWorker/MessagePort/envelope failure after resources close. */
  onTerminalError?: (error: Error) => void;
  /** Compiles the engine for the first engine worker before this page knows
   * it owns the cache; `null` leaves the compile to the worker. Defaults to
   * the production asset outside the dev server. */
  compileEngine?: (() => Promise<CompiledEngine>) | null;
  gracefulTimeoutMs?: number;
  /** Privacy-safe lifecycle recorder supplied by the browser host. */
  telemetry?: CacheTelemetryRecorderLike;
}

export interface PageAdapterDisposeOptions {
  graceful?: boolean;
  /** Preserve OPFS when a normal page navigation cannot await a drain. */
  preserveDatabase?: boolean;
}

interface CoordinatorConnection {
  worker: SharedWorkerLike;
  transport: EffectWorkerTransport<TabToCoordinatorEnvelope>;
}

const DEFAULT_GRACEFUL_TIMEOUT_MS = 10_000;
const DEFAULT_CLEANUP_TIMEOUT_MS = 30_000;

const withVersion = <
  T extends { coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION },
>(
  value: T extends unknown ? Omit<T, 'coordinatorVersion'> : never
): T =>
  ({
    coordinatorVersion: CACHE_COORDINATOR_PROTOCOL_VERSION,
    ...value,
  }) as unknown as T;

const defaultSharedWorkerFactory = (
  identity: CoordinatorIdentity
): SharedWorkerLike =>
  new SharedWorker(
    new URL('./cache.coordinator.shared-worker.ts', import.meta.url),
    { type: 'module', name: coordinatorWorkerName(identity) }
  );

const defaultDedicatedWorkerFactory = (
  scope: string,
  ownerEpoch: number
): DedicatedWorkerLike =>
  new Worker(new URL('./cache.engine-worker.ts', import.meta.url), {
    type: 'module',
    name: `graphql-cache-engine:${scope}:${ownerEpoch}`,
  });

const PREFETCH_EVENT_NAMES: Partial<
  Record<CacheTelemetryEventName, CacheTelemetryEventName>
> = {
  'graphql_cache.wasm_download': 'graphql_cache.wasm_prefetch_download',
  'graphql_cache.wasm_compile': 'graphql_cache.wasm_prefetch_compile',
};

const compileProductionEngine =
  (telemetry: CacheTelemetryRecorderLike) =>
  async (): Promise<CompiledEngine> => {
    // The same asset the engine worker would load: the worker only takes a
    // module compiled from it.
    const url = new URL('../wasm/cache_wasm_bg.wasm', import.meta.url);
    const now = (): number => performance.now();
    // Recorded apart from the worker's own download and compile: a follower
    // tab compiles ahead too, and no engine starts from it.
    const prefetchTelemetry = {
      record: (event: CacheTelemetryObservation) =>
        telemetry.record({
          ...event,
          name: PREFETCH_EVENT_NAMES[event.name] ?? event.name,
        }),
    };
    return {
      assetUrl: url.href,
      module: await compileCacheWasm(url, prefetchTelemetry, now),
    };
  };

const defaultCleanupWorkerFactory = (scope: string): DedicatedWorkerLike =>
  new Worker(new URL('./cache.engine-worker.ts', import.meta.url), {
    type: 'module',
    name: `graphql-cache-cleanup:${scope}`,
  });

/**
 * Import-safe page endpoint for the browser coordinator topology.
 * SharedWorker creation starts on first use; DedicatedWorker creation starts
 * only after a current-epoch election.
 */
export class CacheCoordinatorPageAdapter {
  readonly tabId: string;
  onmessage: ((event: MessageEvent<WorkerMessage>) => void) | null = null;

  private readonly createSharedWorker: (
    scope: string,
    generation: number
  ) => SharedWorkerLike;
  private readonly createDedicatedWorker: (
    scope: string,
    ownerEpoch: number
  ) => DedicatedWorkerLike;
  private readonly lockManager: Pick<LockManager, 'request'> | undefined;
  private readonly gracefulTimeoutMs: number;
  private readonly visibility: CacheCoordinatorPageAdapterOptions['visibility'];
  private lastVisibility: boolean | undefined;
  private readonly onVisibilityChange = (): void => {
    if (!this.registered || this.closed) return;
    const visible = this.visibility?.visibilityState !== 'hidden';
    if (visible === this.lastVisibility) return;
    this.lastVisibility = visible;
    this.postCoordinator(
      withVersion<TabToCoordinatorEnvelope>({
        kind: 'tab-visibility',
        tabId: this.tabId,
        visible,
      })
    );
  };
  private coordinatorConnection: CoordinatorConnection | undefined;
  private engineWorker: DedicatedWorkerLike | undefined;
  private compiledEnginePort: MessagePort | undefined;
  private ownerEpoch: number | undefined;
  private registered = false;
  private startPromise: Promise<void> | undefined;
  private resolveRegistration: (() => void) | undefined;
  private rejectRegistration: ((error: Error) => void) | undefined;
  private readonly queuedRequests: CacheRequest[] = [];
  private releaseLivenessLock: (() => void) | undefined;
  private coordinatorWatch: AbortController | undefined;
  private disposePromise: Promise<void> | undefined;
  private resolveDispose: (() => void) | undefined;
  private gracefulTimeout: ReturnType<typeof setTimeout> | undefined;
  private disposeMode: 'graceful' | 'navigation' | 'abrupt' | undefined;
  private pagehideRegistered = false;
  private terminalErrorReported = false;
  private readonly terminatedOwnerEpochs = new Set<number>();
  private highestOwnerEpochSeen = 0;
  private latestEngineReplacedEpoch = 0;
  private latestReadStateEpoch = 0;
  private startupProgress:
    | Extract<CoordinatorToTabEnvelope, { kind: 'engine-startup' }>
    | undefined;
  private closed = false;
  private staleCleanupStarted = false;
  private cleanupWorker: DedicatedWorkerLike | undefined;
  private readonly telemetry: CacheTelemetryRecorderLike;
  private readonly now = (): number =>
    globalThis.performance?.now() ?? Date.now();

  /** This page runs the cache's engine, or is starting it. */
  get hostsEngine(): boolean {
    return this.ownerEpoch !== undefined;
  }

  constructor(private readonly options: CacheCoordinatorPageAdapterOptions) {
    if (!options.scope) throw new Error('cache coordinator scope is required');
    if (
      options.hotCapacity !== undefined &&
      (!Number.isSafeInteger(options.hotCapacity) || options.hotCapacity <= 0)
    ) {
      throw new Error('hot capacity must be a positive integer');
    }
    this.tabId = options.tabId ?? crypto.randomUUID();
    this.visibility =
      options.visibility ??
      (typeof document === 'undefined' ? undefined : document);
    this.createSharedWorker =
      options.createSharedWorker ??
      ((scope, generation) =>
        defaultSharedWorkerFactory({
          scope,
          buildTime: options.buildTime ?? APP_BUILD_TIME,
          generation,
        }));
    this.createDedicatedWorker =
      options.createDedicatedWorker ?? defaultDedicatedWorkerFactory;
    this.lockManager = options.lockManager;
    this.gracefulTimeoutMs =
      options.gracefulTimeoutMs ?? DEFAULT_GRACEFUL_TIMEOUT_MS;
    this.telemetry = isolateCacheTelemetry(options.telemetry);
  }

  /** Acquires tab liveness and registers without constructing an engine. */
  start(): Promise<void> {
    if (this.closed) return Promise.reject(new Error('page adapter is closed'));
    if (this.startPromise) return this.startPromise;
    this.startPromise = new Promise<void>((resolve, reject) => {
      this.resolveRegistration = resolve;
      this.rejectRegistration = reject;
    });
    void this.connect().catch((error: unknown) => {
      // Explicit disposal can settle start while lock acquisition is pending.
      // A later lock-manager rejection belongs to that closed attempt.
      if (this.closed) return;
      this.failTerminal(
        error instanceof Error ? error : new Error(String(error))
      );
    });
    return this.startPromise;
  }

  /** Queues unchanged cache RPC until registration and engine readiness. */
  postMessage(request: CacheRequest): void {
    if (!isCacheRequest(request)) {
      const error = new Error('invalid cache request');
      this.options.onProtocolError?.(error);
      if (
        typeof (request as { id?: unknown })?.id === 'number' &&
        Number.isSafeInteger((request as { id: number }).id)
      ) {
        this.emit({
          id: (request as { id: number }).id,
          ok: false,
          error: error.message,
        });
      }
      return;
    }
    if (this.closed) {
      this.emit({ id: request.id, ok: false, error: 'page adapter is closed' });
      return;
    }
    if (!this.registered) {
      this.queuedRequests.push(request);
      void this.start().catch(() => undefined);
      return;
    }
    this.postCoordinator(
      withVersion<TabToCoordinatorEnvelope>({
        kind: 'cache-request',
        tabId: this.tabId,
        request,
      })
    );
  }

  /** Asks the coordinator to answer, through `onPong`; whether it was asked. */
  ping(): boolean {
    if (this.closed || !this.registered) return false;
    return this.postCoordinator(
      withVersion<TabToCoordinatorEnvelope>({ kind: 'ping', tabId: this.tabId })
    );
  }

  /** Drains gracefully, preserves storage for navigation, or drops abruptly. */
  dispose(options: PageAdapterDisposeOptions = {}): Promise<void> {
    const graceful = options.graceful === true;
    const preserveDatabase = !graceful && options.preserveDatabase === true;
    if (this.disposePromise) {
      if (!graceful && this.disposeMode === 'graceful' && !this.closed) {
        if (preserveDatabase) {
          this.disposeMode = 'navigation';
          this.departForNavigation(
            'page navigation interrupted graceful page disposal'
          );
        } else {
          this.disposeMode = 'abrupt';
          this.abortDispose('pagehide interrupted graceful page disposal');
        }
      }
      return this.disposePromise;
    }
    this.disposePromise = new Promise<void>((resolve) => {
      this.resolveDispose = resolve;
    });
    dropPrefetchedCompiledEngine();
    if (this.closed) {
      this.settleDispose();
      return this.disposePromise;
    }
    if (!this.coordinatorConnection) {
      this.disposeMode = 'abrupt';
      this.closed = true;
      this.registered = false;
      const error = new Error('page adapter was disposed during startup');
      this.rejectStartAndQueued(error);
      this.releaseLiveness();
      this.settleDispose();
      return this.disposePromise;
    }

    if (preserveDatabase) {
      this.disposeMode = 'navigation';
      this.departForNavigation('page navigation');
    } else if (graceful && this.ownerEpoch !== undefined) {
      this.disposeMode = 'graceful';
      const ownerEpoch = this.ownerEpoch;
      if (
        !this.postCoordinator(
          withVersion<TabToCoordinatorEnvelope>({
            kind: 'graceful-departure',
            tabId: this.tabId,
            ownerEpoch,
          })
        )
      ) {
        return this.disposePromise;
      }
      this.gracefulTimeout = setTimeout(() => {
        this.gracefulTimeout = undefined;
        if (!this.closed) this.departForNavigation('graceful drain timed out');
      }, this.gracefulTimeoutMs);
    } else {
      this.disposeMode = 'abrupt';
      this.abortDispose('page disposed without graceful drain');
    }
    return this.disposePromise;
  }

  private departForNavigation(reason: string): void {
    this.clearGracefulTimeout();
    const ownerEpoch = this.ownerEpoch;
    if (ownerEpoch !== undefined) {
      this.terminateEngine(ownerEpoch, reason, false);
      if (!this.closed) {
        this.postCoordinator(
          withVersion<TabToCoordinatorEnvelope>({
            kind: 'navigation-departure',
            tabId: this.tabId,
            ownerEpoch,
            reason,
          })
        );
      }
    } else if (!this.closed) {
      this.postCoordinator(
        withVersion<TabToCoordinatorEnvelope>({
          kind: 'disconnect-tab',
          tabId: this.tabId,
          reason,
        })
      );
    }
    this.finishDispose();
  }

  private abortDispose(reason: string): void {
    this.clearGracefulTimeout();
    if (this.ownerEpoch !== undefined) {
      this.terminateEngine(this.ownerEpoch, reason, false);
    }
    if (!this.closed) {
      this.postCoordinator(
        withVersion<TabToCoordinatorEnvelope>({
          kind: 'disconnect-tab',
          tabId: this.tabId,
          reason,
        })
      );
    }
    this.finishDispose();
  }

  private async connect(): Promise<void> {
    const lockManager = this.lockManager ?? navigator.locks;
    if (
      typeof SharedWorker !== 'function' &&
      this.options.createSharedWorker === undefined
    ) {
      throw new Error('SharedWorker is unavailable');
    }
    if (
      typeof Worker !== 'function' &&
      this.options.createDedicatedWorker === undefined
    ) {
      throw new Error('DedicatedWorker is unavailable');
    }
    if (typeof MessageChannel !== 'function') {
      throw new Error('MessageChannel is unavailable');
    }
    if (!lockManager) throw new Error('Web Locks are unavailable');

    // Most pages become the owner, and their engine worker starts only after
    // the liveness lock, the coordinator and the election. The engine's
    // download and compile run meanwhile, off the main thread.
    const compileEngine =
      this.options.compileEngine === undefined
        ? import.meta.env.DEV || typeof WebAssembly !== 'object'
          ? null
          : compileProductionEngine(this.telemetry)
        : this.options.compileEngine;
    if (compileEngine) prefetchCompiledEngine(compileEngine);

    const livenessLockName = tabLivenessLockName(
      this.options.scope,
      this.tabId
    );
    const lockStartedAt = this.now();
    let acquired: (() => void) | undefined;
    let acquisitionFailed: ((error: Error) => void) | undefined;
    const acquiredPromise = new Promise<void>((resolve, reject) => {
      acquired = resolve;
      acquisitionFailed = reject;
    });
    const heldUntilReleased = new Promise<void>((resolve) => {
      this.releaseLivenessLock = resolve;
    });
    void lockManager
      .request(livenessLockName, { mode: 'exclusive' }, async (lock) => {
        if (!lock) {
          acquisitionFailed?.(new Error('tab liveness lock was not acquired'));
          return;
        }
        acquired?.();
        await heldUntilReleased;
      })
      .catch((error: unknown) => {
        acquisitionFailed?.(
          error instanceof Error ? error : new Error(String(error))
        );
      });
    try {
      await acquiredPromise;
    } catch (error) {
      this.telemetry.record({
        name: 'graphql_cache.lock_wait',
        operationCategory: 'lifecycle',
        outcome: 'error',
        ...describeCacheError(error),
        durationMs: this.now() - lockStartedAt,
      });
      throw error;
    }
    this.telemetry.record({
      name: 'graphql_cache.lock_wait',
      operationCategory: 'lifecycle',
      outcome: 'success',
      errorCode: 'none',
      durationMs: this.now() - lockStartedAt,
    });
    if (this.closed) return;

    const { coordinatorGeneration } = this.options;
    const generation = coordinatorGeneration
      ? await coordinatorGeneration()
      : 0;
    if (this.closed) return;

    const worker = this.createSharedWorker(this.options.scope, generation);
    const closeUnpublishedWorker = (): void => {
      try {
        worker.onerror = null;
      } catch {
        // Raw endpoint closure remains authoritative during failed setup.
      }
      this.closePort(worker.port);
    };
    let transport: EffectWorkerTransport<TabToCoordinatorEnvelope>;
    try {
      worker.onerror = (event) => {
        event.preventDefault();
        this.failTerminal(
          new Error(event.message || 'SharedWorker transport error')
        );
      };
      transport = createEffectWorkerTransport<
        CoordinatorToTabEnvelope,
        TabToCoordinatorEnvelope
      >({
        endpoint: worker as SharedWorker,
        onMessage: (message) => {
          try {
            this.handleCoordinatorMessage(message);
          } catch (error) {
            this.failTerminal(
              error instanceof Error ? error : new Error(String(error))
            );
          }
        },
        onError: (error) => {
          this.failTerminal(
            error instanceof WorkerRestartedError
              ? error
              : new Error(
                  `coordinator Effect transport failed: ${error.message}`
                )
          );
        },
        closeEndpoint: () => this.closePort(worker.port),
      });
    } catch (error) {
      closeUnpublishedWorker();
      throw error;
    }
    if (this.closed) {
      try {
        worker.onerror = null;
      } catch {
        // The transport still owns endpoint closure below.
      }
      void Effect.runPromise(transport.close()).catch(() => undefined);
      return;
    }
    this.coordinatorConnection = { worker, transport };
    void transport.ready.catch(() => undefined);
    this.lastVisibility = this.visibility?.visibilityState !== 'hidden';
    this.postCoordinator(
      withVersion<TabToCoordinatorEnvelope>({
        kind: 'register-tab',
        scope: this.options.scope,
        tabId: this.tabId,
        livenessLockName,
        visible: this.lastVisibility,
        hotCapacity: this.options.hotCapacity,
        buildTime: this.options.buildTime ?? APP_BUILD_TIME,
        generation,
      })
    );
  }

  private handleCoordinatorMessage(rawMessage: unknown): void {
    const parsed = validateCoordinatorToTabEnvelope(rawMessage);
    if (!parsed.ok) {
      this.failTerminal(new Error(parsed.error));
      return;
    }
    const message = parsed.value;
    if (message.kind === 'cache-read-availability') {
      if (!this.registered) {
        this.failTerminal(new Error('owner handoff preceded registration'));
      } else if (
        message.ownerEpoch >=
        Math.max(this.latestEngineReplacedEpoch, this.latestReadStateEpoch)
      ) {
        this.latestReadStateEpoch = message.ownerEpoch;
        // Another page runs the engine: a compile kept for this one is only
        // memory until this page is elected, which then compiles again.
        if (
          message.state === 'ready' &&
          message.ownerEpoch !== this.ownerEpoch
        ) {
          dropPrefetchedCompiledEngine();
        }
        this.options.onCacheReadAvailabilityChanged?.(message.state);
      }
      return;
    }
    switch (message.kind) {
      case 'registered':
        if (message.tabId !== this.tabId || this.registered) {
          this.failTerminal(
            new Error('invalid coordinator registration acknowledgement')
          );
          return;
        }
        this.registered = true;
        if (message.coordinatorLockName) {
          this.coordinatorWatch = new AbortController();
          fireAndForget(
            this.watchCoordinator(
              message.coordinatorLockName,
              this.coordinatorWatch.signal
            ),
            'graphql-cache-coordinator'
          );
        }
        // Another visible tab runs the engine: this one compiled ahead for a
        // worker it will not start. Elected later, its worker compiles.
        if (message.ownerElsewhere) dropPrefetchedCompiledEngine();
        this.resolveRegistration?.();
        this.resolveRegistration = undefined;
        this.rejectRegistration = undefined;
        this.registerPagehide();
        this.visibility?.addEventListener(
          'visibilitychange',
          this.onVisibilityChange
        );
        this.onVisibilityChange();
        for (const request of this.queuedRequests.splice(0)) {
          this.postMessage(request);
        }
        break;
      case 'become-owner':
        if (
          message.tabId !== this.tabId ||
          message.scope !== this.options.scope
        ) {
          this.failTerminal(
            new Error('coordinator elected the wrong page or scope')
          );
          return;
        }
        if (
          message.ownerEpoch <= this.highestOwnerEpochSeen ||
          this.terminatedOwnerEpochs.has(message.ownerEpoch)
        ) {
          this.failTerminal(
            new Error(
              `coordinator elected stale or duplicate owner epoch ${message.ownerEpoch}`
            )
          );
          return;
        }
        this.highestOwnerEpochSeen = message.ownerEpoch;
        this.spawnEngine(message);
        break;
      case 'cache-message':
        this.emit(message.message);
        break;
      case 'terminate-engine':
        if (message.tabId !== this.tabId) {
          this.failTerminal(new Error('coordinator terminated the wrong page'));
          return;
        }
        if (
          !this.terminateEngine(message.ownerEpoch, message.reason, false) &&
          !this.terminatedOwnerEpochs.has(message.ownerEpoch)
        ) {
          this.failTerminal(
            new Error('coordinator terminated an unknown owner epoch')
          );
        }
        // The epoch this page was draining is over: nothing is left to drain.
        if (this.disposeMode === 'graceful' && !this.closed)
          this.departForNavigation(message.reason);
        break;
      case 'retire-complete':
        if (
          message.tabId !== this.tabId ||
          !this.terminateEngine(
            message.ownerEpoch,
            'graceful engine retirement completed',
            false
          )
        ) {
          this.failTerminal(
            new Error('coordinator retired the wrong page or owner epoch')
          );
          return;
        }
        this.finishDispose();
        break;
      case 'engine-startup': {
        if (!this.registered) {
          this.failTerminal(new Error('engine startup preceded registration'));
          return;
        }
        const previous = this.startupProgress;
        if (
          previous &&
          (message.ownerEpoch < previous.ownerEpoch ||
            (message.ownerEpoch === previous.ownerEpoch &&
              message.phase === previous.phase))
        )
          return;
        if (
          previous?.ownerEpoch === message.ownerEpoch &&
          ENGINE_STARTUP_PHASES.indexOf(message.phase) <
            ENGINE_STARTUP_PHASES.indexOf(previous.phase)
        ) {
          this.failTerminal(new Error('engine startup phase moved backwards'));
          return;
        }
        this.startupProgress = message;
        this.options.onStartupProgress?.(message);
        break;
      }
      case 'engine-replaced':
        if (
          message.ownerEpoch <= this.latestEngineReplacedEpoch ||
          message.ownerEpoch < this.latestReadStateEpoch
        )
          return;
        this.latestEngineReplacedEpoch = message.ownerEpoch;
        // Another page's engine replaced the last one, as when this page
        // registered during a drain: its compile ahead is only memory.
        if (message.ownerEpoch !== this.ownerEpoch)
          dropPrefetchedCompiledEngine();
        this.highestOwnerEpochSeen = Math.max(
          this.highestOwnerEpochSeen,
          message.ownerEpoch
        );
        this.options.onEngineReplaced?.(
          message.ownerEpoch,
          message.openOutcome,
          message.queue
        );
        break;
      case 'protocol-error': {
        const error = new Error(message.error);
        if (!this.registered) this.failTerminal(error);
        else this.options.onProtocolError?.(error);
        break;
      }
      case 'pong':
        this.options.onPong?.();
        break;
      case 'connection-closed':
        this.failTerminal(new WorkerRestartedError(message.reason, 'closed'));
        break;
      case 'cache-unavailable':
        this.options.onCacheUnavailable?.(
          message.reason,
          message.unavailableReason
        );
        break;
      case 'cache-superseded':
        this.options.onCacheSuperseded?.(message.reason);
        break;
      case 'remove-stale-databases':
        // Only the engine's current owner cleans up, once per page.
        if (
          message.tabId === this.tabId &&
          message.ownerEpoch === this.ownerEpoch
        ) {
          fireAndForget(
            this.removeStaleDatabases(),
            'graphql-cache-coordinator'
          );
        }
        break;
    }
  }

  /** Lists OPFS first so the second WASM instance starts only when needed. */
  private async removeStaleDatabases(): Promise<void> {
    if (this.staleCleanupStarted || this.closed) return;
    this.staleCleanupStarted = true;
    const scope = this.options.scope;
    let stale: string[];
    try {
      stale = staleCacheDatabaseIdentities(
        scope,
        await (this.options.listOpfsRootNames ?? listOpfsRootNames)()
      );
    } catch {
      return;
    }
    if (stale.length === 0 || this.closed) return;
    let worker: DedicatedWorkerLike;
    try {
      worker = (
        this.options.createCleanupWorker ?? defaultCleanupWorkerFactory
      )(scope);
    } catch {
      this.recordStaleCleanup(undefined);
      return;
    }
    this.cleanupWorker = worker;
    const channel = new MessageChannel();
    const result = await new Promise<CleanupToPageEnvelope | undefined>(
      (resolve) => {
        const timer = setTimeout(
          () => resolve(undefined),
          this.options.cleanupTimeoutMs ?? DEFAULT_CLEANUP_TIMEOUT_MS
        );
        const settle = (value: CleanupToPageEnvelope | undefined) => {
          clearTimeout(timer);
          resolve(value);
        };
        channel.port1.onmessage = (event) => {
          const parsed = validateCleanupToPageEnvelope(event.data);
          settle(parsed.ok ? parsed.value : undefined);
        };
        worker.onerror = (event) => {
          event.preventDefault();
          settle(undefined);
        };
        try {
          worker.postMessage(
            withVersion<PageToCleanupEnvelope>({
              kind: 'remove-stale-databases',
              scope,
            }),
            [channel.port2]
          );
        } catch {
          settle(undefined);
        }
      }
    );
    this.closePort(channel.port1);
    this.terminateCleanupWorker();
    this.recordStaleCleanup(result);
  }

  private recordStaleCleanup(result: CleanupToPageEnvelope | undefined): void {
    if (!result || result.failed) {
      this.telemetry.record({
        name: 'graphql_cache.owner',
        operationCategory: 'storage',
        outcome: 'error',
        ownerEvent: 'stale-databases-removed',
        errorCode: result ? 'opfs-io' : 'timeout',
        count: result?.removed ?? 0,
      });
    } else if (result.removed > 0) {
      this.telemetry.record({
        name: 'graphql_cache.owner',
        operationCategory: 'storage',
        outcome: 'success',
        ownerEvent: 'stale-databases-removed',
        count: result.removed,
      });
    }
    if (result && result.keptWithQueuedMutations > 0) {
      this.telemetry.record({
        name: 'graphql_cache.owner',
        operationCategory: 'storage',
        outcome: 'success',
        ownerEvent: 'stale-database-kept',
        count: result.keptWithQueuedMutations,
      });
    }
  }

  private terminateCleanupWorker(): void {
    const worker = this.cleanupWorker;
    this.cleanupWorker = undefined;
    if (!worker) return;
    try {
      worker.onerror = null;
      worker.terminate();
    } catch {
      // A failed cleanup worker only delays deletion to a later owner.
    }
  }

  private spawnEngine(
    election: Extract<CoordinatorToTabEnvelope, { kind: 'become-owner' }>
  ): void {
    if (this.engineWorker || this.ownerEpoch !== undefined) {
      this.failTerminal(
        new Error('coordinator elected a page that already owns an engine')
      );
      return;
    }
    const worker = this.createDedicatedWorker(
      this.options.scope,
      election.ownerEpoch
    );
    this.engineWorker = worker;
    this.ownerEpoch = election.ownerEpoch;
    this.options.onOwnerChanged?.(election.ownerEpoch);
    this.options.onWorkerCreated?.(worker, election.ownerEpoch);

    worker.onerror = (event) => {
      event.preventDefault();
      this.engineFailed(
        election.ownerEpoch,
        event.message || 'dedicated engine worker error'
      );
    };
    worker.onmessageerror = () => {
      this.engineFailed(
        election.ownerEpoch,
        'dedicated engine worker messageerror'
      );
    };

    const directChannel = new MessageChannel();
    if (
      !this.postCoordinator(
        withVersion<TabToCoordinatorEnvelope>({
          kind: 'attach-engine-port',
          tabId: this.tabId,
          ownerEpoch: election.ownerEpoch,
          enginePort: directChannel.port1,
        }),
        [directChannel.port1],
        [directChannel.port1]
      )
    ) {
      this.closePort(directChannel.port2);
      return;
    }
    const compiledEngineChannel = new MessageChannel();
    try {
      worker.postMessage(
        withVersion<PageToEngineEnvelope>({
          kind: 'activate-engine',
          scope: election.scope,
          tabId: this.tabId,
          ownerEpoch: election.ownerEpoch,
          databaseAction: election.databaseAction,
          ownerLockName: election.ownerLockName,
          hotCapacity: election.hotCapacity,
        }),
        [directChannel.port2, compiledEngineChannel.port2]
      );
      this.compiledEnginePort = compiledEngineChannel.port1;
      offerCompiledEngine(compiledEngineChannel.port1);
    } catch (error) {
      this.closePort(directChannel.port2);
      this.closePort(compiledEngineChannel.port1);
      this.closePort(compiledEngineChannel.port2);
      this.failTerminal(
        error instanceof Error ? error : new Error(String(error))
      );
    }
  }

  private engineFailed(ownerEpoch: number, reason: string): void {
    this.terminateEngine(ownerEpoch, reason, true);
    // A page that is leaving takes its engine with it either way.
    if (this.disposeMode === 'graceful' && !this.closed)
      this.departForNavigation(reason);
  }

  private terminateEngine(
    ownerEpoch: number,
    reason: string,
    reportLoss: boolean
  ): boolean {
    if (!this.engineWorker || this.ownerEpoch !== ownerEpoch) return false;
    const worker = this.engineWorker;
    let cleanupError: Error | undefined;
    try {
      worker.onerror = null;
    } catch (error) {
      cleanupError = error instanceof Error ? error : new Error(String(error));
    }
    try {
      worker.onmessageerror = null;
    } catch (error) {
      cleanupError ??=
        error instanceof Error ? error : new Error(String(error));
    }
    try {
      worker.terminate();
    } catch (error) {
      cleanupError ??=
        error instanceof Error ? error : new Error(String(error));
    }
    if (this.compiledEnginePort) this.closePort(this.compiledEnginePort);
    this.compiledEnginePort = undefined;
    this.terminatedOwnerEpochs.add(ownerEpoch);
    this.engineWorker = undefined;
    this.ownerEpoch = undefined;
    try {
      this.options.onOwnerChanged?.(undefined);
      this.options.onWorkerTerminated?.(ownerEpoch, reason);
    } catch (error) {
      cleanupError ??=
        error instanceof Error ? error : new Error(String(error));
    }
    if (cleanupError) {
      this.failTerminal(cleanupError);
    } else if (reportLoss && this.coordinatorConnection && !this.closed) {
      this.postCoordinator(
        withVersion<TabToCoordinatorEnvelope>({
          kind: 'engine-lost',
          tabId: this.tabId,
          ownerEpoch,
          reason,
        })
      );
    }
    return true;
  }

  private emit(message: WorkerMessage): void {
    this.onmessage?.({ data: message } as MessageEvent<WorkerMessage>);
  }

  private postCoordinator(
    message: TabToCoordinatorEnvelope,
    transfer: Transferable[] = [],
    untransferredPorts: MessagePort[] = []
  ): boolean {
    const connection = this.coordinatorConnection;
    if (!connection) {
      for (const untransferredPort of untransferredPorts) {
        this.closePort(untransferredPort);
      }
      if (!this.closed) {
        this.failTerminal(new Error('coordinator MessagePort is unavailable'));
      }
      return false;
    }
    try {
      Effect.runSync(connection.transport.send(message, transfer));
      return true;
    } catch (error) {
      for (const untransferredPort of untransferredPorts) {
        this.closePort(untransferredPort);
      }
      this.failTerminal(
        error instanceof Error ? error : new Error(String(error))
      );
      return false;
    }
  }

  private registerPagehide(): void {
    if (this.pagehideRegistered || typeof addEventListener !== 'function') {
      return;
    }
    this.pagehideRegistered = true;
    addEventListener('pagehide', this.onPagehide);
  }

  private unregisterPagehide(): void {
    if (!this.pagehideRegistered) return;
    this.pagehideRegistered = false;
    removeEventListener('pagehide', this.onPagehide);
  }

  private readonly onPagehide = (): void => {
    fireAndForget(
      this.dispose({ graceful: false, preserveDatabase: true }),
      'graphql-cache-coordinator'
    );
  };

  private failTerminal(error: Error): void {
    if (this.terminalErrorReported) return;
    this.terminalErrorReported = true;
    dropPrefetchedCompiledEngine();
    this.closed = true;
    this.registered = false;
    this.terminateCleanupWorker();
    this.clearGracefulTimeout();
    if (this.ownerEpoch !== undefined) {
      this.terminateEngine(this.ownerEpoch, error.message, false);
    }
    this.closeCoordinatorPort();
    this.releaseLiveness();
    this.rejectStartAndQueued(error);
    this.settleDispose();
    try {
      this.options.onTerminalError?.(error);
    } catch {
      // Terminal cleanup is complete; observers cannot reopen the transport.
    }
  }

  private finishDispose(): void {
    this.closed = true;
    this.registered = false;
    this.terminateCleanupWorker();
    this.clearGracefulTimeout();
    this.closeCoordinatorPort();
    this.releaseLiveness();
    this.rejectStartAndQueued(new Error('page adapter was disposed'));
    this.settleDispose();
  }

  private rejectStartAndQueued(error: Error): void {
    // A page that leaves before owning the cache keeps no compile ahead.
    dropPrefetchedCompiledEngine();
    this.rejectRegistration?.(error);
    this.rejectRegistration = undefined;
    this.resolveRegistration = undefined;
    for (const request of this.queuedRequests.splice(0)) {
      try {
        this.emit({ id: request.id, ok: false, error: error.message });
      } catch {
        // One consumer callback cannot prevent settlement of later requests.
      }
    }
  }

  /**
   * A crashed coordinator closes no port and sends nothing: the browser only
   * frees its lock. Shared, so that a frozen page given the lock keeps no other
   * page from noticing.
   */
  private async watchCoordinator(
    lockName: string,
    signal: AbortSignal
  ): Promise<void> {
    try {
      await (this.lockManager ?? navigator.locks).request(
        lockName,
        { mode: 'shared', signal },
        () => undefined
      );
    } catch (error) {
      if (signal.aborted) return;
      throw error;
    }
    if (signal.aborted) return;
    this.failTerminal(
      new WorkerRestartedError('cache coordinator ended', 'ended')
    );
  }

  private closeCoordinatorPort(): void {
    this.unregisterPagehide();
    this.coordinatorWatch?.abort();
    this.coordinatorWatch = undefined;
    this.visibility?.removeEventListener(
      'visibilitychange',
      this.onVisibilityChange
    );
    const connection = this.coordinatorConnection;
    this.coordinatorConnection = undefined;
    if (!connection) return;
    try {
      connection.worker.onerror = null;
    } catch {
      // Continue closing even if a test double rejects detachment.
    }
    void Effect.runPromise(connection.transport.close()).catch(() => undefined);
  }

  private closePort(port: Pick<MessagePort, 'close'>): void {
    try {
      port.close();
    } catch {
      // Closing is best-effort after ownership has already been abandoned.
    }
  }

  private clearGracefulTimeout(): void {
    if (this.gracefulTimeout === undefined) return;
    clearTimeout(this.gracefulTimeout);
    this.gracefulTimeout = undefined;
  }

  private settleDispose(): void {
    this.resolveDispose?.();
    this.resolveDispose = undefined;
  }

  private releaseLiveness(): void {
    const release = this.releaseLivenessLock;
    this.releaseLivenessLock = undefined;
    try {
      release?.();
    } catch {
      // Promise resolvers do not throw, but cleanup must remain exception-safe.
    }
  }
}

/** Creates a lazy, import-safe page coordinator endpoint. */
export function createCacheCoordinatorPageAdapter(
  options: CacheCoordinatorPageAdapterOptions
): CacheCoordinatorPageAdapter {
  return new CacheCoordinatorPageAdapter(options);
}
