import * as Effect from 'effect/Effect';
import { match } from 'ts-pattern';
import type { CacheResponse } from '../protocol';
import {
  type CacheResetReason,
  type CacheTelemetryObservation,
  type CacheTelemetryRecorderLike,
  classifyCacheError,
  describeCacheError,
  isolateCacheTelemetry,
  NOOP_CACHE_TELEMETRY,
  operationCategoryForRequest,
} from '../telemetry';
import { workerCacheTelemetry } from '../telemetry-relay';
import {
  type CoordinatorAction,
  CoordinatorCore,
  type CoordinatorSnapshot,
  type CoordinatorState,
  type OwnerLockUnavailableReason,
  SETTLEMENT_WAIT_LIMIT_MS,
  SETTLEMENT_WAIT_MS,
  startupPhaseMayTouchStorage,
} from './coordinator-core';
import {
  CoordinatorHandoff,
  OWNER_HANDOFF_READ_TIMEOUT_MS,
} from './coordinator-handoff';
import {
  type ActivationFailureCode,
  CACHE_COORDINATOR_PROTOCOL_VERSION,
  type CoordinatorIdentity,
  type CoordinatorToEngineEnvelope,
  type CoordinatorToTabEnvelope,
  coordinatorLivenessLockName,
  databaseOwnerLockName,
  type EngineFatalCode,
  type EngineOpenOutcome,
  type EngineToCoordinatorEnvelope,
  generationFromCoordinatorLockName,
  type TabToCoordinatorEnvelope,
  tabIdFromLivenessLockName,
  tabLivenessLockName,
  validateEngineToCoordinatorEnvelope,
  validateTabToCoordinatorEnvelope,
} from './coordinator-protocol';
import {
  CACHE_TAKEOVER_VERSION,
  type CacheTakeoverChannel,
  type CacheTakeoverMessage,
  type CacheTakeoverRequest,
  openCacheTakeoverChannel,
} from './coordinator-takeover';
import {
  createEffectWorkerTransport,
  type EffectWorkerTransport,
} from './effect-worker-transport';
import {
  ENGINE_ASSET_LOAD_TIMEOUT_MS,
  ENGINE_DATABASE_OPEN_TIMEOUT_MS,
  HIDDEN_SETTLEMENT_STARTUP_TIMEOUT_MS,
  LOCK_QUERY_TIMEOUT_MS,
  OWNER_LOCK_WAIT_TIMEOUT_MS,
  TAKEOVER_REPLY_TIMEOUT_MS,
} from './startup';
import { VisibleTime } from './visible-time';

export interface CoordinatorMessagePort {
  onmessage: ((event: MessageEvent<unknown>) => void) | null;
  onmessageerror: ((event: MessageEvent<unknown>) => void) | null;
  postMessage(message: unknown, transfers?: Transferable[]): void;
  close(): void;
  start(): void;
}

export type CancelLivenessWatch = () => void;

export interface CoordinatorRouterOptions {
  assetLoadTimeoutMs?: number;
  ownerLockWaitTimeoutMs?: number;
  /** How long a takeover request waits for the holding build to agree. */
  takeoverReplyTimeoutMs?: number;
  openTakeoverChannel?: (
    scope: string,
    onMessage: (message: CacheTakeoverMessage) => void
  ) => CacheTakeoverChannel | undefined;
  activationTimeoutMs?: number;
  heartbeatIntervalMs?: number;
  heartbeatTimeoutMs?: number;
  hideGraceMs?: number;
  /** How long a hidden owner keeps serving while no other tab is visible;
   * `hideGraceMs` where the browser may freeze a page without telling it. */
  hiddenIdleMs?: number;
  handoffReadTimeoutMs?: number;
  verifyTabLockHeld?: (lockName: string) => Promise<boolean>;
  holdCoordinatorLock?: (lockName: string, onLost: () => void) => Promise<void>;
  /** Takes a lock from whoever holds it, and gives it up at once. */
  stealLock?: (lockName: string) => Promise<void>;
  /** Ends this worker, whose locks the browser then frees. */
  endCoordinator?: () => void;
  verifyOwnerLockHeld?: VerifyOwnerLockHeld;
  /** Names of every Web Lock currently held in this storage partition. */
  queryHeldLockNames?: () => Promise<string[]>;
  watchTabLock?: (
    lockName: string,
    onReleased: () => void
  ) => CancelLivenessWatch;
  setTimeout?: typeof globalThis.setTimeout;
  clearTimeout?: typeof globalThis.clearTimeout;
  queueMicrotask?: typeof globalThis.queueMicrotask;
  telemetry?: CacheTelemetryRecorderLike;
}

type TabConnection = {
  port: CoordinatorMessagePort;
  cancelLivenessWatch: CancelLivenessWatch;
};

type PendingRegistration = { cancelled: boolean; tabId: string };

/** This coordinator's request for another build's database, per activation. */
type PendingTakeover = {
  tabId: string;
  ownerEpoch: number;
  requestId: string;
  granted: boolean;
  timer: ReturnType<typeof setTimeout> | undefined;
};

type VerifyOwnerLockHeld = (
  lockName: string,
  clientId: string | undefined
) => Promise<boolean>;

type EngineRoute = {
  tabId: string;
  ownerEpoch: number;
  /** Who holds the owner lock for this engine, once it is ready. */
  ownerLockClientId?: string;
  transport: EffectWorkerTransport<CoordinatorToEngineEnvelope>;
};

/** How far a drain is in the time it gets. `timer` is set while time counts. */
type DrainWatch = {
  ownerEpoch: number;
  checks: number;
  remainingMs: number;
  startedAt: number;
  timer: ReturnType<typeof setTimeout> | undefined;
};

type OwnerHide = {
  ownerEpoch: number;
  since: number;
  /** When the scheduled drain runs; it only ever moves earlier. */
  drainAt: number | undefined;
  timer: ReturnType<typeof setTimeout> | undefined;
};

/**
 * Whether this browser's pages are frozen only after saying so (Chromium's
 * `freeze` event), or not at all while hidden (desktop Gecko). WebKit may
 * suspend a hidden page without a word, and a suspended owner keeps the
 * database from every other tab, so there a hidden owner drains as soon as
 * before; so it does in Gecko on Android, which can suspend background tabs.
 */
export function keepsHiddenOwners(
  agent: { userAgent?: string; userAgentData?: unknown } | undefined = (
    globalThis as {
      navigator?: { userAgent?: string; userAgentData?: unknown };
    }
  ).navigator
): boolean {
  if (!agent) return false;
  if (agent.userAgentData !== undefined) return true;
  const userAgent = agent.userAgent ?? '';
  return /\bFirefox\/\d/.test(userAgent) && !/\bAndroid\b/.test(userAgent);
}

/** How long a write waits for an owner while some page is visible. */
export const QUEUED_WRITE_TIMEOUT_MS = 30_000;
const DEFAULT_HEARTBEAT_INTERVAL_MS = 2_000;
/** How often to look for a silent owner's page when looking fails. */
const MAX_PAGE_PROBES = 3;
const DEFAULT_HEARTBEAT_TIMEOUT_MS = 5_000;
/** How long an owner whose page is hidden keeps serving while another tab is
 * visible to take over. Looking at another tab for less is no reason to move
 * the engine. */
const DEFAULT_HIDE_GRACE_MS = 1_000;
/**
 * How long an owner whose page is hidden keeps serving while no other tab is
 * visible. Replacing it costs a cold engine and a cache generation change, so a
 * tab switched away from and back keeps its engine. It stays below the five
 * minutes after which Chromium may freeze a background page, so the owner
 * parks before then; a page Chromium freezes sooner says so with a `freeze`
 * event, and leaves as for the back-forward cache.
 */
export const HIDDEN_OWNER_IDLE_MS = 3 * 60_000;
/** How often a drain's engine is looked for, a heartbeat timeout apart, before
 * the drain is cut short. */
const MAX_DRAIN_CHECKS = 3;
/** How many departed tab ids a long-lived coordinator remembers. */
const DEPARTED_TAB_MEMORY = 256;
/** Failed attempts after which pages are told to run uncached meanwhile. */
const OUTAGE_AFTER_FAILED_ATTEMPTS = 5;
const RECOVERY_RETRY_BASE_DELAY_MS = 100;
const RECOVERY_RETRY_MAX_DELAY_MS = 30_000;

const recoveryRetryDelayMs = (failureCount: number): number =>
  Math.min(
    RECOVERY_RETRY_BASE_DELAY_MS * 2 ** (failureCount - 1),
    RECOVERY_RETRY_MAX_DELAY_MS
  );

const errorMessage = (error: unknown): string =>
  error instanceof Error ? error.message : String(error);

const resetReasonForOpenOutcome = (
  outcome: EngineOpenOutcome
): CacheResetReason => {
  switch (outcome) {
    case 'reset-incompatible':
      return 'namespace-mismatch';
    case 'reset-corrupt':
      return 'integrity-failure';
    case 'reset-storage-uncertain':
      return 'storage-reset-required';
    case 'opened-existing':
    case 'opened-new':
      return 'unknown';
  }
};

type WithoutVersion<T> = T extends unknown
  ? Omit<T, 'coordinatorVersion'>
  : never;

const envelope = <
  T extends { coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION },
>(
  value: WithoutVersion<T>
): T =>
  ({
    coordinatorVersion: CACHE_COORDINATOR_PROTOCOL_VERSION,
    ...value,
  }) as unknown as T;

/** Probes lock ownership without queuing behind or stealing the held lock. */
export async function verifyExclusiveLockHeld(
  lockName: string
): Promise<boolean> {
  return await navigator.locks.request(
    lockName,
    { mode: 'exclusive', ifAvailable: true },
    (lock) => lock === null
  );
}

/**
 * Whether `clientId` holds the lock. The engine of another build may hold it
 * under the same name. Anyone counts when the browser did not tell the client.
 */
async function verifyClientHoldsLock(
  lockName: string,
  clientId: string | undefined
): Promise<boolean> {
  if (clientId === undefined) return await verifyExclusiveLockHeld(lockName);
  const snapshot = await navigator.locks.query();
  return (snapshot.held ?? []).some(
    (lock) => lock.name === lockName && lock.clientId === clientId
  );
}

/** The locks somebody holds for their life. A shared one is a page's that was
 * only told the holder is gone, and keeps it while it is frozen. */
export async function queryHeldLockNames(): Promise<string[]> {
  const snapshot = await navigator.locks.query();
  return (snapshot.held ?? []).flatMap((lock) =>
    lock.name === undefined || lock.mode === 'shared' ? [] : [lock.name]
  );
}

/** Takes a lock that ends with this worker, or when another context steals it.
 * Resolves once it is held. */
export function holdLockForLife(
  lockName: string,
  onLost: () => void
): Promise<void> {
  return new Promise((resolve, reject) => {
    let held = false;
    navigator.locks
      .request(lockName, { mode: 'exclusive' }, () => {
        held = true;
        resolve();
        return new Promise<never>(() => undefined);
      })
      .catch((error: unknown) => {
        if (held) onLost();
        else reject(error);
      });
  });
}

async function stealLock(lockName: string): Promise<void> {
  await navigator.locks.request(
    lockName,
    { mode: 'exclusive', steal: true },
    () => undefined
  );
}

/** Waits for the page's liveness lock to be released or abandoned. */
export function watchTabLivenessLock(
  lockName: string,
  onReleased: () => void
): CancelLivenessWatch {
  const abortController = new AbortController();
  void navigator.locks
    .request(
      lockName,
      { mode: 'exclusive', signal: abortController.signal },
      (lock) => {
        if (lock) onReleased();
      }
    )
    .catch((error: unknown) => {
      if (
        !abortController.signal.aborted &&
        (!(error instanceof DOMException) || error.name !== 'AbortError')
      ) {
        console.error('[graphql-cache] tab liveness watch failed');
      }
    });
  return () => abortController.abort();
}

// The SharedWorker has no app Telemetry; its console is the error channel.
function reportCoordinatorTaskFailure(error: unknown): void {
  console.error('[graphql-cache] coordinator task failed', error);
}

/** SharedWorker adapter around the deterministic coordinator state machine. */
export class CoordinatorRouter {
  private coreValue: CoordinatorCore | undefined;
  private hotCapacity: number | undefined;
  private readonly tabs = new Map<string, TabConnection>();
  /** Recently departed tabs, whose liveness locks can outlast their
   * departure but never belong to another build. */
  private readonly departedTabIds = new Set<string>();
  private readonly portTabs = new Map<CoordinatorMessagePort, string>();
  private readonly pendingRegistrations = new Map<
    CoordinatorMessagePort,
    PendingRegistration
  >();
  private engineRoute: EngineRoute | undefined;
  private activationTimer: ReturnType<typeof setTimeout> | undefined;
  /** The running startup watchdog has the hidden budget, not the phase's. */
  private activationBudgetHidden = false;
  private heartbeatIntervalTimer: ReturnType<typeof setTimeout> | undefined;
  private heartbeatTimeoutTimer: ReturnType<typeof setTimeout> | undefined;
  private drain: DrainWatch | undefined;
  private ownerHide: OwnerHide | undefined;
  private queuedWriteTimer: ReturnType<typeof setTimeout> | undefined;
  private readonly visibleTime = new VisibleTime(() => this.now());
  private nextHeartbeatId = 1;
  private pendingHeartbeat:
    | { ownerEpoch: number; heartbeatId: number }
    | undefined;

  private readonly assetLoadTimeoutMs: number;
  private readonly ownerLockWaitTimeoutMs: number;
  private readonly takeoverReplyTimeoutMs: number;
  private readonly openTakeoverChannel: NonNullable<
    CoordinatorRouterOptions['openTakeoverChannel']
  >;
  private takeoverChannel: CacheTakeoverChannel | undefined;
  private takeover: PendingTakeover | undefined;
  /** The newest app build among this coordinator's registered pages. */
  private buildTime = 0;
  private readonly activationTimeoutMs: number;
  private readonly heartbeatIntervalMs: number;
  private readonly heartbeatTimeoutMs: number;
  private readonly hideGraceMs: number;
  private readonly hiddenIdleMs: number;
  private readonly verifyTabLockHeld: (lockName: string) => Promise<boolean>;
  private readonly holdCoordinatorLock: (
    lockName: string,
    onLost: () => void
  ) => Promise<void>;
  private readonly stealLock: (lockName: string) => Promise<void>;
  private readonly endCoordinator: () => void;
  /** Why this coordinator serves nobody any more. */
  private endedReason: string | undefined;
  /** The lock's name, once held. */
  private coordinatorLock: Promise<string | undefined> | undefined;
  private readonly verifyOwnerLockHeld: VerifyOwnerLockHeld;
  private readonly queryHeldLockNames: () => Promise<string[]>;
  private readonly watchTabLock: (
    lockName: string,
    onReleased: () => void
  ) => CancelLivenessWatch;
  private readonly setTimeoutFn: typeof globalThis.setTimeout;
  private readonly clearTimeoutFn: typeof globalThis.clearTimeout;
  private readonly queueMicrotaskFn: typeof globalThis.queueMicrotask;
  private readonly telemetry: CacheTelemetryRecorderLike;
  private readonly handoff: CoordinatorHandoff;
  private readonly routeStarted = new Map<
    number,
    {
      startedAt: number;
      ownerEpoch: number;
      category: ReturnType<typeof operationCategoryForRequest>;
    }
  >();
  private readonly activationStarted = new Map<number, number>();
  private readonly pendingRecoveryResetEpochs = new Map<
    number,
    CacheResetReason
  >();
  private nextRecoveryResetReason: CacheResetReason | undefined;
  private readonly resetRequiredEpochs = new Set<number>();
  private recoveryAttemptCount = 0;
  /** The last owner whose engine answered a request beyond the handshake. */
  private answeringOwnerEpoch: number | undefined;
  /** When the engine that now runs, or ran last, had opened the database. */
  private openedAt: number | undefined;
  /** When a newer build began waiting for claimed heads. */
  private settlementWaitStartedAt: number | undefined;
  private settlementWaitTimer: ReturnType<typeof setTimeout> | undefined;
  private claimsCloseTimer: ReturnType<typeof setTimeout> | undefined;
  private recoveryRetryTimer: ReturnType<typeof setTimeout> | undefined;
  private readonly now = (): number =>
    globalThis.performance?.now() ?? Date.now();

  constructor(options: CoordinatorRouterOptions = {}) {
    this.assetLoadTimeoutMs =
      options.assetLoadTimeoutMs ?? ENGINE_ASSET_LOAD_TIMEOUT_MS;
    this.ownerLockWaitTimeoutMs =
      options.ownerLockWaitTimeoutMs ?? OWNER_LOCK_WAIT_TIMEOUT_MS;
    this.takeoverReplyTimeoutMs =
      options.takeoverReplyTimeoutMs ?? TAKEOVER_REPLY_TIMEOUT_MS;
    this.openTakeoverChannel =
      options.openTakeoverChannel ?? openCacheTakeoverChannel;
    this.activationTimeoutMs =
      options.activationTimeoutMs ?? ENGINE_DATABASE_OPEN_TIMEOUT_MS;
    this.heartbeatIntervalMs =
      options.heartbeatIntervalMs ?? DEFAULT_HEARTBEAT_INTERVAL_MS;
    this.heartbeatTimeoutMs =
      options.heartbeatTimeoutMs ?? DEFAULT_HEARTBEAT_TIMEOUT_MS;
    this.hideGraceMs = options.hideGraceMs ?? DEFAULT_HIDE_GRACE_MS;
    this.hiddenIdleMs = Math.max(
      this.hideGraceMs,
      options.hiddenIdleMs ??
        (keepsHiddenOwners() ? HIDDEN_OWNER_IDLE_MS : this.hideGraceMs)
    );
    this.verifyTabLockHeld =
      options.verifyTabLockHeld ?? verifyExclusiveLockHeld;
    this.holdCoordinatorLock = options.holdCoordinatorLock ?? holdLockForLife;
    this.stealLock = options.stealLock ?? stealLock;
    this.endCoordinator = options.endCoordinator ?? (() => undefined);
    this.verifyOwnerLockHeld =
      options.verifyOwnerLockHeld ?? verifyClientHoldsLock;
    this.queryHeldLockNames = options.queryHeldLockNames ?? queryHeldLockNames;
    this.watchTabLock = options.watchTabLock ?? watchTabLivenessLock;
    this.setTimeoutFn =
      options.setTimeout ?? globalThis.setTimeout.bind(globalThis);
    this.clearTimeoutFn =
      options.clearTimeout ?? globalThis.clearTimeout.bind(globalThis);
    this.queueMicrotaskFn =
      options.queueMicrotask ?? globalThis.queueMicrotask.bind(globalThis);
    this.telemetry = isolateCacheTelemetry(
      options.telemetry ??
        (typeof window === 'undefined'
          ? workerCacheTelemetry()
          : NOOP_CACHE_TELEMETRY)
    );
    this.handoff = new CoordinatorHandoff({
      timeoutMs: options.handoffReadTimeoutMs ?? OWNER_HANDOFF_READ_TIMEOUT_MS,
      setTimeout: this.setTimeoutFn,
      clearTimeout: this.clearTimeoutFn,
      now: this.now,
      telemetry: this.telemetry,
      onChange: (availability) =>
        this.broadcast(
          envelope<CoordinatorToTabEnvelope>({
            kind: 'cache-read-availability',
            ...availability,
          })
        ),
    });
  }

  get core(): CoordinatorCore | undefined {
    return this.coreValue;
  }

  snapshot(): CoordinatorSnapshot | undefined {
    return this.coreValue?.snapshot();
  }

  connect(port: CoordinatorMessagePort): void {
    port.onmessage = (event: MessageEvent<unknown>) => {
      this.handleTabMessage(port, event.data, event.ports).catch(
        reportCoordinatorTaskFailure
      );
    };
    port.onmessageerror = () => {
      const tabId = this.portTabs.get(port);
      if (tabId) {
        const reason = 'tab MessagePort messageerror';
        // Only what the page sends is lost: it can still be told.
        this.postToTab(
          tabId,
          envelope<CoordinatorToTabEnvelope>({
            kind: 'connection-closed',
            reason,
          })
        );
        this.loseTab(tabId, reason);
        return;
      }
      const registration = this.pendingRegistrations.get(port);
      if (registration) {
        registration.cancelled = true;
        if (this.pendingRegistrations.get(port) === registration) {
          this.pendingRegistrations.delete(port);
        }
      }
      port.close();
    };
    port.start();
  }

  async handleTabMessage(
    port: CoordinatorMessagePort,
    rawMessage: unknown,
    transferredPorts: readonly MessagePort[] = []
  ): Promise<void> {
    const parsed = validateTabToCoordinatorEnvelope(rawMessage);
    if (!parsed.ok) {
      this.postProtocolError(port, parsed.error);
      return;
    }
    const message = parsed.value;
    if (this.endedReason !== undefined) {
      this.closeConnection(port, this.endedReason);
      return;
    }
    if (transferredPorts.length !== 0) {
      for (const transferredPort of transferredPorts) transferredPort.close();
      this.postProtocolError(
        port,
        'coordinator envelope transferred unexpected event ports'
      );
      return;
    }
    if (message.kind === 'register-tab') {
      await this.register(port, message);
      return;
    }

    const tabId = this.portTabs.get(port);
    if (!tabId) {
      this.postProtocolError(port, 'message arrived before tab registration');
      return;
    }
    if (message.tabId !== tabId) {
      this.postProtocolError(
        port,
        'message tab id does not match the registered port'
      );
      return;
    }
    const core = this.coreValue;
    if (!core) {
      this.postProtocolError(port, 'coordinator is not initialized');
      return;
    }

    match(message)
      .with({ kind: 'tab-visibility' }, ({ visible }) => {
        const before = core.state;
        const actions = core.setTabVisibility(tabId, visible);
        this.recordStartupTakenOver(before, actions);
        this.applyActions(actions);
      })
      .with({ kind: 'ping' }, () => {
        this.postToTab(
          tabId,
          envelope<CoordinatorToTabEnvelope>({ kind: 'pong' })
        );
      })
      .with({ kind: 'cache-request' }, ({ request }) => {
        this.applyActions(
          core.request(tabId, request, this.visibleTime.elapsedMs)
        );
      })
      .with({ kind: 'attach-engine-port' }, ({ ownerEpoch, enginePort }) => {
        this.attachEnginePort(tabId, ownerEpoch, enginePort);
      })
      .with({ kind: 'graceful-departure' }, ({ ownerEpoch }) => {
        this.departGracefully(tabId, ownerEpoch);
      })
      .with({ kind: 'navigation-departure' }, ({ ownerEpoch, reason }) => {
        this.departForNavigation(tabId, ownerEpoch, reason);
      })
      .with({ kind: 'engine-lost' }, ({ ownerEpoch, reason }) => {
        this.failOwner(tabId, ownerEpoch, reason);
      })
      .with({ kind: 'disconnect-tab' }, ({ reason }) => {
        this.loseTab(tabId, reason);
      })
      .exhaustive(() =>
        this.postProtocolError(port, 'unknown coordinator message kind')
      );
  }

  private async register(
    port: CoordinatorMessagePort,
    message: Extract<TabToCoordinatorEnvelope, { kind: 'register-tab' }>
  ): Promise<void> {
    if (this.portTabs.has(port) || this.pendingRegistrations.has(port)) {
      this.postProtocolError(port, 'MessagePort already registered');
      return;
    }
    if (this.tabs.has(message.tabId)) {
      this.postProtocolError(port, 'tab id is already registered');
      port.close();
      return;
    }
    const expectedLockName = tabLivenessLockName(message.scope, message.tabId);
    if (message.livenessLockName !== expectedLockName) {
      this.postProtocolError(
        port,
        'tab registered without the expected liveness-lock name'
      );
      port.close();
      return;
    }
    if (this.coreValue && this.coreValue.scope !== message.scope) {
      this.postProtocolError(port, 'coordinator scope mismatch');
      port.close();
      return;
    }
    if (this.coreValue && this.hotCapacity !== message.hotCapacity) {
      this.postProtocolError(port, 'coordinator hot-capacity mismatch');
      port.close();
      return;
    }

    const registration: PendingRegistration = {
      cancelled: false,
      tabId: message.tabId,
    };
    this.pendingRegistrations.set(port, registration);
    this.coordinatorLock ??= this.takeCoordinatorLock({
      scope: message.scope,
      buildTime: message.buildTime,
      generation: message.generation ?? 0,
    });
    let lockHeld = false;
    let coordinatorLockName: string | undefined;
    try {
      [lockHeld, coordinatorLockName] = await Promise.all([
        this.verifyTabLockHeld(message.livenessLockName),
        this.coordinatorLock,
      ]);
    } catch {
      if (
        registration.cancelled ||
        this.pendingRegistrations.get(port) !== registration
      ) {
        return;
      }
      this.pendingRegistrations.delete(port);
      this.postProtocolError(port, 'tab liveness-lock verification failed');
      port.close();
      return;
    }
    if (
      registration.cancelled ||
      this.pendingRegistrations.get(port) !== registration
    ) {
      return;
    }
    this.pendingRegistrations.delete(port);
    if (!lockHeld) {
      this.postProtocolError(
        port,
        'tab registration requires an already-held liveness lock'
      );
      port.close();
      return;
    }
    // Recheck after the asynchronous lock probe so concurrent registrations
    // cannot race a duplicate tab or mismatched first scope into the router.
    if (this.portTabs.has(port) || this.tabs.has(message.tabId)) {
      this.postProtocolError(port, 'tab registration raced another port');
      port.close();
      return;
    }
    if (
      this.coreValue &&
      (this.coreValue.scope !== message.scope ||
        this.hotCapacity !== message.hotCapacity)
    ) {
      this.postProtocolError(port, 'coordinator registration raced a mismatch');
      port.close();
      return;
    }

    if (!this.coreValue) {
      this.coreValue = new CoordinatorCore(message.scope);
      this.hotCapacity = message.hotCapacity;
      this.takeoverChannel = this.openTakeoverChannel(
        message.scope,
        (takeover) => this.handleTakeoverMessage(takeover)
      );
    }
    this.buildTime = Math.max(this.buildTime, message.buildTime);
    let connection: TabConnection;
    const cancelLivenessWatch = this.watchTabLock(
      message.livenessLockName,
      () => {
        const current = this.tabs.get(message.tabId);
        if (current && current === connection) {
          this.loseTab(message.tabId, 'tab liveness lock was released');
        }
      }
    );
    connection = { port, cancelLivenessWatch };
    this.tabs.set(message.tabId, connection);
    this.portTabs.set(port, message.tabId);
    // Lets the tab drop an engine it compiled ahead for a worker it won't start.
    const ownerElsewhere = this.coreValue.ownedByAnotherVisibleTab(
      message.tabId
    );
    this.postToTab(
      message.tabId,
      envelope<CoordinatorToTabEnvelope>({
        kind: 'registered',
        tabId: message.tabId,
        ...(ownerElsewhere ? { ownerElsewhere: true } : {}),
        ...(coordinatorLockName === undefined ? {} : { coordinatorLockName }),
      })
    );
    const before = this.coreValue.state;
    const actions = this.coreValue.registerTab(message.tabId, message.visible);
    this.recordStartupTakenOver(before, actions);
    const previousReadState = this.handoff.readState;
    this.applyActions(actions);
    const readState = this.handoff.readState;
    // A changed state was already broadcast to this registered connection.
    if (readState !== undefined && readState === previousReadState)
      this.postToTab(
        message.tabId,
        envelope<CoordinatorToTabEnvelope>({
          kind: 'cache-read-availability',
          ...readState,
        })
      );
    // Late joiners must use the same startup budget as the elected owner.
    if (!actions.some((action) => action.kind === 'elect-owner')) {
      const progress = this.startupProgress();
      if (progress) this.postToTab(message.tabId, progress);
    }
  }

  /** A shown tab took over a hidden startup: that owner left before it was
   * ready, and a wipe it was to make passes to the next one. */
  private recordStartupTakenOver(
    before: CoordinatorState,
    actions: readonly CoordinatorAction[]
  ): void {
    if (
      before.kind === 'activating' &&
      actions.some(
        (action) =>
          action.kind === 'release-owner' &&
          action.ownerEpoch === before.ownerEpoch
      )
    )
      this.recordOwnerLeft(before.ownerEpoch, {
        outcome: 'graceful',
        ownerEvent: 'replacement',
      });
  }

  /** Without it pages work, but don't notice this coordinator's end. */
  private async takeCoordinatorLock(
    identity: CoordinatorIdentity
  ): Promise<string | undefined> {
    const lockName = coordinatorLivenessLockName(identity, crypto.randomUUID());
    try {
      await this.holdCoordinatorLock(lockName, () =>
        this.end('another coordinator took over')
      );
    } catch (error) {
      reportCoordinatorTaskFailure(error);
      return;
    }
    let timer: ReturnType<typeof setTimeout> | undefined;
    try {
      await Promise.race([
        this.endOlderGenerations(identity),
        new Promise<never>((_resolve, reject) => {
          timer = setTimeout(
            () => reject(new Error('the browser does not list its locks')),
            LOCK_QUERY_TIMEOUT_MS
          );
        }),
      ]);
    } catch (error) {
      reportCoordinatorTaskFailure(error);
    } finally {
      clearTimeout(timer);
    }
    return lockName;
  }

  /**
   * Leaves one coordinator of this build: the newest generation. Run while
   * holding the own lock, so of two that start at once at least one sees the
   * other. Taking the lock of an older one ends it, and tells its pages even
   * where it no longer runs.
   */
  private async endOlderGenerations(
    identity: CoordinatorIdentity
  ): Promise<void> {
    const others = (await this.queryHeldLockNames()).flatMap((lockName) => {
      const generation = generationFromCoordinatorLockName(identity, lockName);
      return generation === undefined ? [] : [{ lockName, generation }];
    });
    if (others.some(({ generation }) => generation > identity.generation)) {
      this.end('a newer coordinator runs');
      return;
    }
    await Promise.all(
      others
        .filter(({ generation }) => generation < identity.generation)
        .map(({ lockName }) => this.stealLock(lockName))
    );
  }

  /** Another coordinator of this build serves its pages, so this one ends. Its
   * pages connect to that one, as after a restart. */
  private end(reason: string): void {
    if (this.endedReason !== undefined) return;
    this.endedReason = reason;
    this.telemetry.record({
      name: 'graphql_cache.owner',
      operationCategory: 'lifecycle',
      outcome: 'abrupt',
      ownerEvent: 'coordinator-replaced',
    });
    // Its page ends the engine, unless that page is stuck.
    const route = this.engineRoute;
    if (route)
      this.sendToEngine(
        route,
        envelope<CoordinatorToEngineEnvelope>({
          kind: 'drain-engine',
          ownerEpoch: route.ownerEpoch,
        })
      );
    for (const { port } of this.tabs.values())
      this.closeConnection(port, reason);
    for (const port of this.pendingRegistrations.keys())
      this.closeConnection(port, reason);
    this.pendingRegistrations.clear();
    this.endCoordinator();
  }

  private closeConnection(port: CoordinatorMessagePort, reason: string): void {
    port.postMessage(
      envelope<CoordinatorToTabEnvelope>({ kind: 'connection-closed', reason })
    );
  }

  private attachEnginePort(
    tabId: string,
    ownerEpoch: number,
    transferredPort: MessagePort | undefined
  ): void {
    const core = this.coreValue;
    if (
      !core?.expectsEngine(tabId, ownerEpoch) ||
      !transferredPort ||
      this.engineRoute
    ) {
      transferredPort?.close();
      if (core?.expectsEngine(tabId, ownerEpoch)) {
        this.failOwner(tabId, ownerEpoch, 'invalid direct engine attachment');
      } else {
        this.postProtocolError(
          this.tabs.get(tabId)?.port,
          `stale engine port for epoch ${ownerEpoch}`
        );
      }
      return;
    }

    let route: EngineRoute | undefined;
    let transport: EffectWorkerTransport<CoordinatorToEngineEnvelope>;
    try {
      transport = createEffectWorkerTransport<
        EngineToCoordinatorEnvelope,
        CoordinatorToEngineEnvelope
      >({
        endpoint: transferredPort,
        onMessage: (message) => {
          if (route && this.engineRoute === route) {
            this.handleEngineMessage(route, message);
          }
        },
        onError: (error) => {
          if (route && this.engineRoute === route) {
            this.failOwner(
              tabId,
              ownerEpoch,
              `engine Effect transport failed: ${error.message}`
            );
          }
        },
        closeEndpoint: () => transferredPort.close(),
      });
    } catch (error) {
      transferredPort.close();
      this.failOwner(
        tabId,
        ownerEpoch,
        `engine Effect transport failed: ${errorMessage(error)}`
      );
      return;
    }
    route = { tabId, ownerEpoch, transport };
    this.engineRoute = route;
    void transport.ready.catch(() => undefined);
  }

  private handleEngineMessage(route: EngineRoute, rawMessage: unknown): void {
    const parsed = validateEngineToCoordinatorEnvelope(rawMessage);
    if (!parsed.ok) {
      this.failOwner(
        route.tabId,
        route.ownerEpoch,
        `invalid engine envelope: ${parsed.error}`
      );
      return;
    }
    const message = parsed.value;
    const core = this.coreValue;
    if (!core) return;
    if (
      message.ownerEpoch !== route.ownerEpoch ||
      ('tabId' in message && message.tabId !== route.tabId)
    ) {
      this.failOwner(
        route.tabId,
        route.ownerEpoch,
        'engine envelope owner tuple does not match its direct route'
      );
      return;
    }

    switch (message.kind) {
      case 'engine-assets-ready': {
        // The engine now tries to take the owner lock without touching
        // storage, and gives up by itself if another context keeps it.
        if (!core.beginOwnerLockWait(message.tabId, message.ownerEpoch)) {
          this.failOwner(
            message.tabId,
            message.ownerEpoch,
            'unexpected engine asset readiness'
          );
          break;
        }
        this.armStartupWatchdog(message.tabId, message.ownerEpoch);
        break;
      }
      case 'owner-lock-acquired': {
        if (!core.beginEngineOpen(message.tabId, message.ownerEpoch)) {
          this.failOwner(
            message.tabId,
            message.ownerEpoch,
            'unexpected owner lock acquisition'
          );
          break;
        }
        this.clearTakeover();
        this.armStartupWatchdog(message.tabId, message.ownerEpoch);
        this.sendToEngine(
          route,
          envelope<CoordinatorToEngineEnvelope>({
            kind: 'open-engine',
            ownerEpoch: message.ownerEpoch,
          })
        );
        break;
      }
      case 'owner-lock-busy':
        this.checkBusyOwnerLock(route).catch(reportCoordinatorTaskFailure);
        break;
      case 'owner-lock-unavailable':
        this.closeUnavailable(
          route.tabId,
          route.ownerEpoch,
          'owner-lock-timeout',
          'the engine stopped retrying'
        );
        break;
      case 'engine-ready': {
        const actions = core.engineReady({
          ...message,
          expectedOwnerLockName: databaseOwnerLockName(core.scope),
          hiddenBriefly:
            this.ownerHide?.ownerEpoch === message.ownerEpoch &&
            this.hiddenServingLeft(core, this.ownerHide) > 0,
        });
        const violated = actions.some(
          (action) => action.kind === 'protocol-violation'
        );
        if (!violated) {
          route.ownerLockClientId = message.ownerLockClientId;
          // Accepted readiness proves the storage outcome even if visibility
          // immediately drains this epoch or publishing its actions fails.
          const recoveryResetReason = this.pendingRecoveryResetEpochs.get(
            message.ownerEpoch
          );
          if (recoveryResetReason !== undefined) {
            this.pendingRecoveryResetEpochs.delete(message.ownerEpoch);
            this.recordLogicalResetAndWipe(
              recoveryResetReason,
              message.openOutcome
            );
          } else if (message.openOutcome.startsWith('reset-')) {
            const resetReason = resetReasonForOpenOutcome(message.openOutcome);
            this.recordStorageResetRequired(
              message.ownerEpoch,
              resetReason,
              message.openOutcome
            );
            this.recordLogicalResetAndWipe(
              resetReason,
              message.openOutcome,
              false
            );
          }
        }
        this.applyActions(actions);
        if (violated) {
          if (this.isCurrentOwner(route.tabId, route.ownerEpoch)) {
            this.failOwner(
              route.tabId,
              route.ownerEpoch,
              'engine readiness proof was rejected'
            );
          } else {
            this.postTerminateEngine(
              route.tabId,
              route.ownerEpoch,
              'engine readiness proof was rejected'
            );
          }
          break;
        }
        if (
          core.state.kind === 'active' &&
          core.state.ownerEpoch === message.ownerEpoch
        ) {
          const startedAt = this.activationStarted.get(message.ownerEpoch);
          this.activationStarted.delete(message.ownerEpoch);
          this.telemetry.record({
            name: 'graphql_cache.owner',
            operationCategory: 'lifecycle',
            outcome: 'success',
            ownerEvent: 'activated',
            durationMs:
              startedAt === undefined ? undefined : this.now() - startedAt,
          });
          this.clearActivationTimer();
          this.openedAt = this.now();
          this.scheduleHeartbeat(message.ownerEpoch);
          this.allowStaleDatabaseRemoval(route).catch(
            reportCoordinatorTaskFailure
          );
        }
        break;
      }
      case 'engine-response': {
        const timing = this.routeStarted.get(message.routeId);
        this.routeStarted.delete(message.routeId);
        if (timing) {
          this.telemetry.record({
            name: 'graphql_cache.coordinator_request',
            operationCategory: timing.category,
            outcome: message.response.ok ? 'success' : 'error',
            errorCode: message.response.ok
              ? 'none'
              : classifyCacheError(message.response.error),
            durationMs: this.now() - timing.startedAt,
          });
          if (message.response.ok && timing.category !== 'initialization')
            this.answeringOwnerEpoch = timing.ownerEpoch;
        }
        this.applyActions(
          core.engineResponse(
            message.ownerEpoch,
            message.routeId,
            message.response
          )
        );
        break;
      }
      case 'engine-push':
        this.applyActions(core.enginePush(message.ownerEpoch, message.push));
        break;
      case 'engine-drained': {
        const actions = core.engineDrained(message.tabId, message.ownerEpoch);
        if (actions.some((action) => action.kind === 'protocol-violation')) {
          this.applyActions(actions);
          this.failOwner(
            route.tabId,
            route.ownerEpoch,
            'unexpected engine-drained from current direct route'
          );
          break;
        }
        this.telemetry.record({
          name: 'graphql_cache.owner',
          operationCategory: 'lifecycle',
          outcome: 'graceful',
          ownerEvent: 'graceful-drain-completed',
        });
        this.applyActions(actions);
        break;
      }
      case 'engine-fatal':
        this.failOwner(
          message.tabId,
          message.ownerEpoch,
          message.reason,
          message.fatalCode
        );
        break;
      case 'activation-failed':
        if (message.failureCode === 'storage-busy') {
          this.closeUnavailable(
            route.tabId,
            route.ownerEpoch,
            'files-busy',
            message.reason
          );
          break;
        }
        this.failOwner(
          message.tabId,
          message.ownerEpoch,
          message.reason,
          undefined,
          message.failureCode
        );
        break;
      case 'heartbeat-ack':
        this.acceptHeartbeat(message.ownerEpoch, message.heartbeatId);
        break;
    }
  }

  private applyActions(actions: CoordinatorAction[]): void {
    const core = this.coreValue;
    if (!core) return;
    for (const action of actions) {
      switch (action.kind) {
        case 'elect-owner':
          this.clearEngineWatchdogs();
          this.clearRecoveryRetryTimer();
          this.activationStarted.set(action.ownerEpoch, this.now());
          this.telemetry.record({
            name: 'graphql_cache.owner',
            operationCategory: 'lifecycle',
            outcome: 'success',
            ownerEvent: 'elected',
          });
          if (action.databaseAction === 'wipe-before-open') {
            this.pendingRecoveryResetEpochs.set(
              action.ownerEpoch,
              this.nextRecoveryResetReason ?? 'abrupt-owner-loss'
            );
            this.nextRecoveryResetReason = undefined;
          }
          this.armStartupWatchdog(action.tabId, action.ownerEpoch);
          this.postToTab(
            action.tabId,
            envelope<CoordinatorToTabEnvelope>({
              kind: 'become-owner',
              scope: core.scope,
              tabId: action.tabId,
              ownerEpoch: action.ownerEpoch,
              databaseAction: action.databaseAction,
              ownerLockName: databaseOwnerLockName(core.scope),
              hotCapacity: this.hotCapacity,
            })
          );
          break;
        case 'route-request': {
          this.routeStarted.set(action.routeId, {
            startedAt: this.now(),
            ownerEpoch: action.ownerEpoch,
            category: operationCategoryForRequest(action.request),
          });
          const route = this.engineRoute;
          if (
            !route ||
            route.tabId !== action.ownerTabId ||
            route.ownerEpoch !== action.ownerEpoch
          ) {
            this.failOwner(
              action.ownerTabId,
              action.ownerEpoch,
              'direct engine MessagePort is missing'
            );
            break;
          }
          this.sendToEngine(
            route,
            envelope<CoordinatorToEngineEnvelope>({
              kind: 'engine-request',
              ownerEpoch: action.ownerEpoch,
              routeId: action.routeId,
              request: action.request,
            })
          );
          break;
        }
        case 'deliver-response':
          this.postCacheResponse(action.tabId, action.response);
          break;
        case 'broadcast-push':
          if (action.coalescedCount !== undefined) {
            this.telemetry.record({
              name: 'graphql_cache.change_batch',
              operationCategory: 'invalidation',
              outcome: 'success',
              count: action.coalescedCount,
            });
          }
          this.broadcast(
            envelope<CoordinatorToTabEnvelope>({
              kind: 'cache-message',
              message: action.push,
            })
          );
          break;
        case 'reject-request':
          this.postCacheResponse(action.tabId, {
            id: action.requestId,
            ok: false,
            error: action.error,
            ...(action.errorCode === undefined
              ? {}
              : { errorCode: action.errorCode }),
          });
          break;
        case 'handoff-pending':
          this.handoff.start(action.ownerEpoch, core.hasVisibleTab);
          break;
        case 'drain-owner': {
          if (action.handoff)
            this.handoff.start(action.ownerEpoch, core.hasVisibleTab);
          this.clearActivationTimer();
          this.activationStarted.delete(action.ownerEpoch);
          this.telemetry.record({
            name: 'graphql_cache.owner',
            operationCategory: 'lifecycle',
            outcome: 'graceful',
            ownerEvent: 'graceful-drain-started',
          });
          this.clearHeartbeatTimers();
          const route = this.engineRoute;
          if (
            !route ||
            route.tabId !== action.tabId ||
            route.ownerEpoch !== action.ownerEpoch
          ) {
            this.failOwner(
              action.tabId,
              action.ownerEpoch,
              'direct engine MessagePort disappeared before drain'
            );
            break;
          }
          this.sendToEngine(
            route,
            envelope<CoordinatorToEngineEnvelope>({
              kind: 'drain-engine',
              ownerEpoch: action.ownerEpoch,
            })
          );
          break;
        }
        case 'close-engine-route':
          this.clearEngineWatchdogs();
          if (
            this.engineRoute?.tabId === action.tabId &&
            this.engineRoute.ownerEpoch === action.ownerEpoch
          ) {
            const route = this.engineRoute;
            this.engineRoute = undefined;
            void Effect.runPromise(route.transport.close()).catch(
              () => undefined
            );
          }
          break;
        case 'drop-tab':
          this.removeTabConnection(action.tabId);
          break;
        case 'release-owner':
          this.postTerminateEngine(
            action.tabId,
            action.ownerEpoch,
            action.reason
          );
          break;
        case 'retire-tab':
          this.postToTab(
            action.tabId,
            envelope<CoordinatorToTabEnvelope>({
              kind: 'retire-complete',
              tabId: action.tabId,
              ownerEpoch: action.ownerEpoch,
            })
          );
          this.removeTabConnection(action.tabId);
          break;
        case 'schedule-reset-activation':
          this.scheduleResetActivation();
          break;
        case 'await-settlements': {
          // A head claimed during the wait extends it, up to the limit.
          const now = this.now();
          if (this.settlementWaitStartedAt === undefined) {
            this.settlementWaitStartedAt = now;
            this.telemetry.record({
              name: 'graphql_cache.owner',
              operationCategory: 'lifecycle',
              outcome: 'success',
              ownerEvent: 'settlement-wait-started',
              count: action.claims,
            });
            // A claim made after this still gets its full wait.
            const core = this.coreValue;
            this.claimsCloseTimer = this.setTimeoutFn(() => {
              this.claimsCloseTimer = undefined;
              if (this.coreValue === core && core) core.closeClaims();
            }, SETTLEMENT_WAIT_LIMIT_MS - SETTLEMENT_WAIT_MS);
          }
          const ms = Math.min(
            action.ms,
            this.settlementWaitStartedAt + SETTLEMENT_WAIT_LIMIT_MS - now
          );
          if (this.settlementWaitTimer !== undefined)
            this.clearTimeoutFn(this.settlementWaitTimer);
          const core = this.coreValue;
          this.settlementWaitTimer = this.setTimeoutFn(() => {
            this.settlementWaitTimer = undefined;
            if (this.coreValue === core && core)
              this.applyActions(core.settlementsOverdue());
          }, ms);
          break;
        }
        case 'claim-lease': {
          // Past its lease another page may claim the head, so it is no
          // longer this claim's to settle.
          const core = this.coreValue;
          const { transactionId, leaseGeneration } = action;
          this.setTimeoutFn(() => {
            if (this.coreValue === core && core)
              this.applyActions(
                core.claimLeaseEnded(transactionId, leaseGeneration)
              );
          }, action.ms);
          break;
        }
        case 'settlement-wait-ended': {
          const startedAt = this.settlementWaitStartedAt;
          this.settlementWaitStartedAt = undefined;
          if (this.settlementWaitTimer !== undefined)
            this.clearTimeoutFn(this.settlementWaitTimer);
          this.settlementWaitTimer = undefined;
          if (this.claimsCloseTimer !== undefined)
            this.clearTimeoutFn(this.claimsCloseTimer);
          this.claimsCloseTimer = undefined;
          // Abrupt: a head still out may reach a retired host, and be sent
          // again by a page of the newer build.
          this.telemetry.record({
            name: 'graphql_cache.owner',
            operationCategory: 'lifecycle',
            outcome: action.unsettled > 0 ? 'abrupt' : 'graceful',
            ownerEvent: 'settlement-wait-ended',
            count: action.unsettled,
            durationMs:
              startedAt === undefined ? undefined : this.now() - startedAt,
          });
          break;
        }
        case 'broadcast-cache-unavailable':
          this.broadcast(
            envelope<CoordinatorToTabEnvelope>({
              kind: 'cache-unavailable',
              reason: action.reason,
              unavailableReason: action.unavailableReason,
            })
          );
          break;
        case 'broadcast-cache-superseded':
          this.broadcast(
            envelope<CoordinatorToTabEnvelope>({
              kind: 'cache-superseded',
              reason: action.reason,
            })
          );
          break;
        case 'notify-cache-unavailable':
          this.postToTab(
            action.tabId,
            envelope<CoordinatorToTabEnvelope>({
              kind: 'cache-unavailable',
              reason: action.reason,
              unavailableReason: action.unavailableReason,
            })
          );
          break;
        case 'notify-cache-superseded':
          this.postToTab(
            action.tabId,
            envelope<CoordinatorToTabEnvelope>({
              kind: 'cache-superseded',
              reason: action.reason,
            })
          );
          break;
        case 'broadcast-engine-replaced': {
          this.telemetry.record({
            name: 'graphql_cache.owner',
            operationCategory: 'lifecycle',
            outcome: 'success',
            ownerEvent: 'replacement',
          });
          this.broadcast(
            envelope<CoordinatorToTabEnvelope>({
              kind: 'engine-replaced',
              ownerEpoch: action.ownerEpoch,
              openOutcome: action.openOutcome,
              queue: action.queue,
            })
          );
          // Replacement invalidates host generations and resumes their reads.
          // Reassert the existing pause when this epoch is already draining.
          const readState = this.handoff.readState;
          if (core.state.kind === 'draining' && readState) {
            this.broadcast(
              envelope<CoordinatorToTabEnvelope>({
                kind: 'cache-read-availability',
                ...readState,
              })
            );
          }
          break;
        }
        case 'drop-stale-engine-message':
          this.telemetry.record({
            name: 'graphql_cache.stale_drop',
            operationCategory: 'lifecycle',
            outcome: 'success',
            errorCode: 'owner-lost',
            count: 1,
          });
          break;
        case 'protocol-violation':
          this.telemetry.record({
            name: 'graphql_cache.owner',
            operationCategory: 'lifecycle',
            outcome: 'error',
            ownerEvent:
              action.error.includes('already owns') ||
              action.error.includes('multiple owner')
                ? 'multiple-owner-detected'
                : undefined,
            errorCode: 'protocol',
          });
          this.broadcast(
            envelope<CoordinatorToTabEnvelope>({
              kind: 'protocol-error',
              error: action.error,
            })
          );
          break;
      }
    }
    this.syncReadAvailability();
  }

  private syncReadAvailability(): void {
    const core = this.coreValue;
    if (!core) return;
    this.watchOwnerHide(core);
    this.watchQueuedWrites(core);
    match(core.state)
      .with({ kind: 'parked' }, () =>
        this.handoff.park(core.snapshot().ownerEpoch)
      )
      .with({ kind: 'activating' }, ({ tabId, ownerEpoch }) => {
        if (!core.hasVisibleTab && !core.startsForSettlement)
          this.clearActivationTimer();
        else if (
          this.activationTimer === undefined ||
          // A shown tab now waits for it: the phase gets its whole budget.
          (this.activationBudgetHidden && core.hasVisibleTab)
        )
          this.armStartupWatchdog(tabId, ownerEpoch);
        // Arming can end this owner, whose successor then synced for itself.
        if (core.snapshot().ownerEpoch !== ownerEpoch) return;
        if (this.handoff.transitioning)
          this.handoff.start(ownerEpoch, core.hasVisibleTab);
      })
      .with({ kind: 'draining' }, ({ ownerEpoch }) => {
        this.watchDrain(ownerEpoch);
        if (this.handoff.transitioning)
          this.handoff.start(ownerEpoch, core.hasVisibleTab);
      })
      .with({ kind: 'active' }, ({ ownerEpoch }) => {
        this.drainOnceHiddenLongEnough(core, ownerEpoch);
        this.handoff.ready(ownerEpoch);
      })
      .with({ kind: 'waiting-for-tab' }, { kind: 'resetting-after-loss' }, () =>
        this.handoff.cancel()
      )
      .exhaustive(() =>
        reportCoordinatorTaskFailure(
          new Error('unrecognized coordinator ownership state')
        )
      );
  }

  private startupProgress():
    | Extract<CoordinatorToTabEnvelope, { kind: 'engine-startup' }>
    | undefined {
    const state = this.coreValue?.state;
    if (state?.kind !== 'activating') return;
    return envelope<
      Extract<CoordinatorToTabEnvelope, { kind: 'engine-startup' }>
    >({
      kind: 'engine-startup',
      ownerEpoch: state.ownerEpoch,
      phase: state.phase,
      databaseAction: state.databaseAction,
      timeoutMs: match(state.phase)
        .with('loading-assets', () => this.assetLoadTimeoutMs)
        .with('awaiting-owner-lock', () => this.ownerLockWaitTimeoutMs)
        .with('opening-database', () => this.activationTimeoutMs)
        .exhaustive(() => this.activationTimeoutMs),
    });
  }

  private armStartupWatchdog(tabId: string, ownerEpoch: number): void {
    this.clearActivationTimer();
    const progress = this.startupProgress();
    if (!progress) return;
    this.broadcast(progress);
    // A port that fails here can end this owner and arm the next one's watchdog.
    const state = this.coreValue?.state;
    if (state?.kind !== 'activating' || state.ownerEpoch !== ownerEpoch) return;
    // It can also drop another tab, which arms this owner's on the way.
    this.clearActivationTimer();
    // A hidden startup may be suspended by the browser while we wait to park
    // it. Resume the phase budget when there is a visible consumer again,
    // unless the engine is wanted for a head out: then a newer build would
    // open the free database under it, so another tab tries soon.
    const hidden = !this.coreValue?.hasVisibleTab;
    if (hidden && !this.coreValue?.startsForSettlement) return;
    const { phase } = progress;
    const shortened = hidden && phase === 'loading-assets';
    const timeoutMs = shortened
      ? Math.min(progress.timeoutMs, HIDDEN_SETTLEMENT_STARTUP_TIMEOUT_MS)
      : progress.timeoutMs;
    const reason = match(phase)
      .with('loading-assets', () => 'engine asset loading watchdog timed out')
      .with('awaiting-owner-lock', () => 'engine owner lock watchdog timed out')
      .with(
        'opening-database',
        () => 'engine database opening watchdog timed out'
      )
      .exhaustive(() => 'engine startup watchdog timed out');
    const timer = this.setTimeoutFn(() => {
      this.endSilentOwner(
        tabId,
        ownerEpoch,
        reason,
        () => this.activationTimer === timer
      ).catch(reportCoordinatorTaskFailure);
    }, timeoutMs);
    this.activationTimer = timer;
    this.activationBudgetHidden = shortened;
  }

  /** Tab ids holding this scope's liveness locks without registering here,
   * so they belong to another coordinator: another deployed build. */
  private async otherBuildTabIds(): Promise<string[] | undefined> {
    const core = this.coreValue;
    if (!core) return;
    let names: string[];
    try {
      names = await this.queryHeldLockNames();
    } catch {
      return;
    }
    const known = new Set([...this.tabs.keys(), ...this.departedTabIds]);
    for (const registration of this.pendingRegistrations.values()) {
      known.add(registration.tabId);
    }
    return names.flatMap((name) => {
      const tabId = tabIdFromLivenessLockName(core.scope, name);
      return tabId === undefined || known.has(tabId) ? [] : [tabId];
    });
  }

  /** This build's previous owner frees the lock within milliseconds. While
   * another build has live tabs, the lock is likely theirs, so ask for it. */
  private async checkBusyOwnerLock(route: EngineRoute): Promise<void> {
    if (this.takeover?.ownerEpoch === route.ownerEpoch) return;
    const others = await this.otherBuildTabIds();
    const state = this.coreValue?.state;
    if (
      !others?.length ||
      this.engineRoute !== route ||
      state?.kind !== 'activating' ||
      state.ownerEpoch !== route.ownerEpoch ||
      state.phase !== 'awaiting-owner-lock'
    ) {
      return;
    }
    this.requestTakeover(route);
  }

  /** Ends this attempt without touching storage again: the owner lock stayed
   * with another context, or it kept the database files open. */
  private closeUnavailable(
    tabId: string,
    ownerEpoch: number,
    reason: OwnerLockUnavailableReason | 'files-busy' | 'superseded',
    detail: string
  ): void {
    const core = this.coreValue;
    if (!core) return;
    const state = core.state;
    const filesBusy = reason === 'files-busy';
    const actions = match(reason)
      .with('files-busy', () => core.storageBusy(tabId, ownerEpoch))
      .with('superseded', () => core.heldByNewerBuild(tabId, ownerEpoch))
      .otherwise((lockReason) =>
        core.ownerLockUnavailable(tabId, ownerEpoch, lockReason)
      );
    if (actions.length === 0) return;
    this.handoff.cancel();
    this.activationStarted.delete(ownerEpoch);
    // Storage was not changed, or a busy wipe removed only part of it, so a
    // pending recovery wipe carries over to the next attempt exactly as after
    // a navigation departure.
    const wipePending =
      state.kind === 'activating' &&
      state.databaseAction === 'wipe-before-open';
    const interruptedResetReason = wipePending
      ? this.pendingRecoveryResetEpochs.get(ownerEpoch)
      : undefined;
    if (interruptedResetReason !== undefined) {
      this.pendingRecoveryResetEpochs.delete(ownerEpoch);
      this.nextRecoveryResetReason = interruptedResetReason;
    }
    this.telemetry.record({
      name: 'graphql_cache.owner',
      operationCategory: 'lifecycle',
      outcome: 'error',
      ownerEvent: filesBusy ? 'storage-busy' : 'owner-lock-unavailable',
      errorCode: filesBusy ? 'opfs-io' : 'lock',
      unavailableReason: reason,
      ...(wipePending ? { resetAttempt: 'wipe-before-open' as const } : {}),
    });
    this.postTerminateEngine(
      tabId,
      ownerEpoch,
      filesBusy
        ? `cache database files stayed busy: ${detail}`
        : `cache database owner lock is unavailable: ${detail}`
    );
    this.clearEngineWatchdogs();
    this.applyActions(actions);
  }

  /** Stale databases are deleted only once no other build could still use
   * them; the cleanup itself also skips any database whose lock is held. */
  private async allowStaleDatabaseRemoval(route: EngineRoute): Promise<void> {
    const others = await this.otherBuildTabIds();
    const state = this.coreValue?.state;
    if (
      others === undefined ||
      others.length > 0 ||
      this.engineRoute !== route ||
      state?.kind !== 'active' ||
      state.ownerEpoch !== route.ownerEpoch
    ) {
      return;
    }
    this.postToTab(
      route.tabId,
      envelope<CoordinatorToTabEnvelope>({
        kind: 'remove-stale-databases',
        tabId: route.tabId,
        ownerEpoch: route.ownerEpoch,
      })
    );
  }

  private scheduleResetActivation(): void {
    const core = this.coreValue;
    if (!core || core.state.kind !== 'resetting-after-loss') return;
    this.recoveryAttemptCount += 1;
    if (this.recoveryAttemptCount > OUTAGE_AFTER_FAILED_ATTEMPTS) {
      this.applyActions(
        core.beginOutage(
          `cache recovery failed after ${OUTAGE_AFTER_FAILED_ATTEMPTS} attempts: ${core.state.reason}`,
          'recovery-failed'
        )
      );
    }
    const activate = () => {
      this.recoveryRetryTimer = undefined;
      if (this.coreValue) {
        this.applyActions(this.coreValue.resumeAfterLoss());
      }
    };
    if (this.recoveryAttemptCount === 1) {
      this.queueMicrotaskFn(activate);
      return;
    }
    const delayMs = recoveryRetryDelayMs(this.recoveryAttemptCount - 1);
    this.clearRecoveryRetryTimer();
    this.recoveryRetryTimer = this.setTimeoutFn(activate, delayMs);
  }

  private resetRecoveryRetries(): void {
    this.recoveryAttemptCount = 0;
    this.clearRecoveryRetryTimer();
  }

  private clearRecoveryRetryTimer(): void {
    if (this.recoveryRetryTimer === undefined) return;
    this.clearTimeoutFn(this.recoveryRetryTimer);
    this.recoveryRetryTimer = undefined;
  }

  private failOwner(
    tabId: string,
    ownerEpoch: number,
    reason: string,
    fatalCode?: EngineFatalCode,
    failureCode?: ActivationFailureCode,
    takenOver = false
  ): void {
    const core = this.coreValue;
    if (!core) return;
    const actions = core.ownerLost(tabId, ownerEpoch, reason, takenOver);
    if (actions.length === 0) return;
    this.handoff.cancel();
    this.activationStarted.delete(ownerEpoch);
    const next = core.state;
    if (
      next.kind === 'resetting-after-loss' &&
      next.databaseAction === 'wipe-before-open'
    ) {
      const pendingReason = this.recordPendingResetFailure(
        ownerEpoch,
        reason,
        failureCode
      );
      const resetReason =
        pendingReason ??
        (fatalCode === 'storage-reset-required'
          ? 'storage-reset-required'
          : 'abrupt-owner-loss');
      this.nextRecoveryResetReason = resetReason;
      if (pendingReason === undefined)
        this.recordStorageResetRequired(ownerEpoch, resetReason);
    }
    this.telemetry.record({
      name: 'graphql_cache.owner',
      operationCategory: 'lifecycle',
      outcome: 'abrupt',
      ownerEvent: 'abrupt-loss',
      ...describeCacheError(reason),
      ...(fatalCode === 'storage-reset-required'
        ? { errorCode: 'storage-reset' as const }
        : {}),
    });
    for (const [routeId, timing] of this.routeStarted) {
      if (timing.ownerEpoch !== ownerEpoch) continue;
      this.routeStarted.delete(routeId);
      this.telemetry.record({
        name: 'graphql_cache.coordinator_request',
        operationCategory: timing.category,
        outcome: 'error',
        errorCode: 'owner-lost',
        durationMs: this.now() - timing.startedAt,
      });
    }
    this.postTerminateEngine(tabId, ownerEpoch, reason);
    this.clearEngineWatchdogs();
    this.applyActions(actions);
  }

  private departGracefully(tabId: string, ownerEpoch: number): void {
    const core = this.coreValue;
    if (!core) return;
    const state = core.state;
    if (
      state.kind !== 'activating' ||
      state.tabId !== tabId ||
      state.ownerEpoch !== ownerEpoch
    ) {
      this.applyActions(core.beginGracefulDeparture(tabId, ownerEpoch));
      return;
    }
    // Its engine is not ready, so there is nothing to drain.
    const reason = 'page disposed before its engine was ready';
    this.postTerminateEngine(tabId, ownerEpoch, reason);
    this.departForNavigation(tabId, ownerEpoch, reason);
  }

  private departForNavigation(
    tabId: string,
    ownerEpoch: number,
    reason: string
  ): void {
    const core = this.coreValue;
    if (!core) return;
    const state = core.state;
    const isCurrentOwner =
      state.kind !== 'waiting-for-tab' &&
      state.kind !== 'parked' &&
      state.kind !== 'resetting-after-loss' &&
      state.tabId === tabId &&
      state.ownerEpoch === ownerEpoch;
    if (!isCurrentOwner) {
      // That epoch ended before the page knew. The page left all the same.
      this.loseTab(tabId, reason);
      return;
    }

    this.recordOwnerLeft(ownerEpoch, {
      outcome: 'graceful',
      ownerEvent: 'navigation-departure',
    });
    this.applyActions(core.departForNavigation(tabId, ownerEpoch, reason));
  }

  private loseTab(tabId: string, reason: string): void {
    const core = this.coreValue;
    if (!core) return;
    const state = core.state;
    if (
      state.kind !== 'waiting-for-tab' &&
      state.kind !== 'parked' &&
      state.kind !== 'resetting-after-loss' &&
      state.tabId === tabId
    ) {
      this.recordOwnerLeft(state.ownerEpoch, {
        outcome: 'abrupt',
        ownerEvent: 'abrupt-loss',
        ...describeCacheError(reason),
      });
      // The page may still be alive after a liveness or MessagePort failure.
      // Tell it to kill the orphanable DedicatedWorker before dropping its port.
      this.postTerminateEngine(tabId, state.ownerEpoch, reason);
    }
    this.applyActions(core.tabLost(tabId, reason));
  }

  /** The owner's page left with its engine: close what was timed for it, and
   * keep the reason for a wipe it did not finish for the next owner. */
  private recordOwnerLeft(
    ownerEpoch: number,
    event: Pick<
      CacheTelemetryObservation,
      'outcome' | 'ownerEvent' | 'errorCode' | 'errorName' | 'errorDetail'
    >
  ): void {
    this.activationStarted.delete(ownerEpoch);
    const interruptedResetReason =
      this.pendingRecoveryResetEpochs.get(ownerEpoch);
    if (interruptedResetReason !== undefined) {
      this.pendingRecoveryResetEpochs.delete(ownerEpoch);
      this.nextRecoveryResetReason = interruptedResetReason;
    }
    this.telemetry.record({
      name: 'graphql_cache.owner',
      operationCategory: 'lifecycle',
      ...event,
    });
    for (const [routeId, timing] of this.routeStarted) {
      if (timing.ownerEpoch !== ownerEpoch) continue;
      this.routeStarted.delete(routeId);
      this.telemetry.record({
        name: 'graphql_cache.coordinator_request',
        operationCategory: timing.category,
        outcome: 'error',
        errorCode: 'owner-lost',
        durationMs: this.now() - timing.startedAt,
      });
    }
    this.clearEngineWatchdogs();
  }

  private recordStorageResetRequired(
    ownerEpoch: number,
    resetReason: CacheResetReason,
    openOutcome?: EngineOpenOutcome
  ): void {
    if (this.resetRequiredEpochs.has(ownerEpoch)) return;
    this.resetRequiredEpochs.add(ownerEpoch);
    this.telemetry.record({
      name: 'graphql_cache.storage_reset_required',
      operationCategory: 'storage',
      outcome: 'error',
      errorCode:
        resetReason === 'namespace-mismatch'
          ? 'schema'
          : resetReason === 'integrity-failure'
            ? 'integrity'
            : 'storage-reset',
      resetReason,
      openOutcome,
    });
  }

  private recordLogicalResetAndWipe(
    resetReason: CacheResetReason,
    openOutcome: EngineOpenOutcome,
    coordinatorWipe = true
  ): void {
    this.telemetry.record({
      name: 'graphql_cache.logical_reset',
      operationCategory: 'storage',
      outcome: 'success',
      errorCode: 'none',
      resetReason,
      openOutcome,
    });
    this.telemetry.record({
      name: 'graphql_cache.reset_wipe',
      operationCategory: 'storage',
      outcome: 'success',
      errorCode: 'none',
      resetReason,
      openOutcome,
      ...(coordinatorWipe ? { resetAttempt: 'wipe-before-open' as const } : {}),
    });
  }

  private recordPendingResetFailure(
    ownerEpoch: number,
    reason: string,
    failureCode?: ActivationFailureCode
  ): CacheResetReason | undefined {
    const resetReason = this.pendingRecoveryResetEpochs.get(ownerEpoch);
    if (resetReason === undefined) return;
    this.pendingRecoveryResetEpochs.delete(ownerEpoch);
    this.telemetry.record({
      name: 'graphql_cache.reset_wipe',
      operationCategory: 'storage',
      outcome: 'error',
      errorCode:
        failureCode === 'recovery-open-failed'
          ? 'storage-reset'
          : classifyCacheError(reason),
      resetReason,
      resetAttempt: 'wipe-before-open',
    });
    return resetReason;
  }

  private isCurrentOwner(tabId: string, ownerEpoch: number): boolean {
    const state = this.coreValue?.state;
    return Boolean(
      state &&
        state.kind !== 'waiting-for-tab' &&
        state.kind !== 'parked' &&
        state.kind !== 'resetting-after-loss' &&
        state.tabId === tabId &&
        state.ownerEpoch === ownerEpoch
    );
  }

  private postTerminateEngine(
    tabId: string,
    ownerEpoch: number,
    reason: string
  ): void {
    this.postToTab(
      tabId,
      envelope<CoordinatorToTabEnvelope>({
        kind: 'terminate-engine',
        tabId,
        ownerEpoch,
        reason,
      })
    );
  }

  private postCacheResponse(tabId: string, response: CacheResponse): void {
    this.postToTab(
      tabId,
      envelope<CoordinatorToTabEnvelope>({
        kind: 'cache-message',
        message: response,
      })
    );
  }

  private postToTab(tabId: string, message: CoordinatorToTabEnvelope): void {
    this.tabs.get(tabId)?.port.postMessage(message);
  }

  private broadcast(message: CoordinatorToTabEnvelope): void {
    for (const connection of this.tabs.values()) {
      connection.port.postMessage(message);
    }
  }

  private postProtocolError(
    port: CoordinatorMessagePort | undefined,
    error: string
  ): void {
    port?.postMessage(
      envelope<CoordinatorToTabEnvelope>({ kind: 'protocol-error', error })
    );
  }

  private removeTabConnection(tabId: string): void {
    const connection = this.tabs.get(tabId);
    if (!connection) return;
    this.tabs.delete(tabId);
    // Tab ids are fresh per page load, so the oldest can be forgotten.
    this.departedTabIds.add(tabId);
    if (this.departedTabIds.size > DEPARTED_TAB_MEMORY) {
      const [oldest] = this.departedTabIds;
      if (oldest !== undefined) this.departedTabIds.delete(oldest);
    }
    this.portTabs.delete(connection.port);
    connection.cancelLivenessWatch();
    connection.port.close();
  }

  private sendToEngine(
    route: EngineRoute,
    message: CoordinatorToEngineEnvelope
  ): boolean {
    try {
      Effect.runSync(route.transport.send(message));
      return true;
    } catch (error) {
      this.failOwner(
        route.tabId,
        route.ownerEpoch,
        `engine Effect transport send failed: ${errorMessage(error)}`
      );
      return false;
    }
  }

  private scheduleHeartbeat(ownerEpoch: number): void {
    this.clearHeartbeatTimers();
    this.heartbeatIntervalTimer = this.setTimeoutFn(() => {
      const route = this.engineRoute;
      const state = this.coreValue?.state;
      if (
        !route ||
        state?.kind !== 'active' ||
        state.ownerEpoch !== ownerEpoch
      ) {
        return;
      }
      const heartbeatId = this.nextHeartbeatId++;
      this.pendingHeartbeat = { ownerEpoch, heartbeatId };
      if (
        !this.sendToEngine(
          route,
          envelope<CoordinatorToEngineEnvelope>({
            kind: 'heartbeat',
            ownerEpoch,
            heartbeatId,
          })
        )
      ) {
        return;
      }
      this.heartbeatTimeoutTimer = this.setTimeoutFn(() => {
        this.checkHeartbeatOwner(route, heartbeatId).catch(
          reportCoordinatorTaskFailure
        );
      }, this.heartbeatTimeoutMs);
    }, this.heartbeatIntervalMs);
  }

  private async checkHeartbeatOwner(
    route: EngineRoute,
    heartbeatId: number
  ): Promise<void> {
    const core = this.coreValue;
    if (!core || this.engineRoute !== route) return;

    // A backgrounded/frozen page can suspend its DedicatedWorker while the
    // SharedWorker keeps running. A missed heartbeat is not evidence of a
    // crash: revoking ownership here wipes healthy storage and can exhaust
    // recovery while the page is still suspended. Only a released physical
    // owner lock confirms silent worker death (terminate() emits no error).
    const lockHeld = await this.ownerLockHeld(core.scope, route);
    // The ack, a graceful drain, or another failure may have won the race
    // while the lock probe was pending. Never act on that stale observation.
    if (
      this.engineRoute !== route ||
      this.pendingHeartbeat?.ownerEpoch !== route.ownerEpoch ||
      this.pendingHeartbeat.heartbeatId !== heartbeatId
    )
      return;
    if (lockHeld) {
      this.scheduleHeartbeat(route.ownerEpoch);
      return;
    }
    // Nothing that arrives now keeps this engine: an answer it sent before it
    // died, or a drain asked of it.
    this.clearHeartbeatTimers();
    this.endUnlockedOwner(core.scope, route);
  }

  /** Ends the wait of a write no engine takes. A parked cache keeps its work. */
  private watchQueuedWrites(core: CoordinatorCore): void {
    this.visibleTime.setRunning(core.hasVisibleTab);
    const oldest = core.oldestQueuedWriteAt;
    if (oldest === undefined || !core.hasVisibleTab) {
      if (this.queuedWriteTimer !== undefined)
        this.clearTimeoutFn(this.queuedWriteTimer);
      this.queuedWriteTimer = undefined;
      return;
    }
    if (this.queuedWriteTimer !== undefined) return;
    this.queuedWriteTimer = this.setTimeoutFn(
      () => {
        this.queuedWriteTimer = undefined;
        this.applyActions(
          core.refuseQueuedWrites(
            this.visibleTime.elapsedMs - QUEUED_WRITE_TIMEOUT_MS
          )
        );
      },
      Math.max(1, oldest + QUEUED_WRITE_TIMEOUT_MS - this.visibleTime.elapsedMs)
    );
  }

  /** Notes since when the owner's page is hidden, from its startup on. */
  private watchOwnerHide(core: CoordinatorCore): void {
    const { ownerEpoch } = core.snapshot();
    const hide = this.ownerHide;
    if (core.ownerHidden && hide?.ownerEpoch === ownerEpoch) return;
    if (hide?.timer !== undefined) this.clearTimeoutFn(hide.timer);
    this.ownerHide = core.ownerHidden
      ? { ownerEpoch, since: this.now(), drainAt: undefined, timer: undefined }
      : undefined;
  }

  /** When a hidden owner stops serving: soon if another tab is visible to take
   * over, else after the idle limit. A drain once due stays due. */
  private hiddenDrainAt(core: CoordinatorCore, hide: OwnerHide): number {
    const due =
      hide.since + (core.hasVisibleTab ? this.hideGraceMs : this.hiddenIdleMs);
    return Math.min(due, hide.drainAt ?? due);
  }

  private hiddenServingLeft(core: CoordinatorCore, hide: OwnerHide): number {
    return this.hiddenDrainAt(core, hide) - this.now();
  }

  private drainOnceHiddenLongEnough(core: CoordinatorCore, ownerEpoch: number) {
    const hide = this.ownerHide;
    if (!hide) return;
    const drainAt = this.hiddenDrainAt(core, hide);
    if (hide.timer !== undefined && hide.drainAt === drainAt) return;
    if (hide.timer !== undefined) this.clearTimeoutFn(hide.timer);
    hide.drainAt = drainAt;
    hide.timer = this.setTimeoutFn(
      () => {
        this.ownerHide = undefined;
        const current = this.coreValue;
        if (!current) return;
        this.telemetry.record({
          name: 'graphql_cache.owner',
          operationCategory: 'lifecycle',
          outcome: 'graceful',
          ownerEvent: current.hasVisibleTab
            ? 'hidden-drain-for-visible-tab'
            : 'hidden-drain-idle-limit',
          durationMs: this.now() - hide.since,
        });
        this.applyActions(current.drainHiddenOwner(ownerEpoch));
      },
      Math.max(0, drainAt - this.now())
    );
  }

  /**
   * Bounds a drain. A stuck engine never ends it, and a dead one cannot: hiding
   * its page stops the heartbeat that would have missed it. Time counts only
   * while somebody waits, as a hidden engine may be suspended.
   */
  private watchDrain(ownerEpoch: number): void {
    const core = this.coreValue;
    if (!core) return;
    this.drain ??= {
      ownerEpoch,
      checks: 0,
      remainingMs: this.heartbeatTimeoutMs,
      startedAt: this.now(),
      timer: undefined,
    };
    const drain = this.drain;
    if (core.hasVisibleTab || core.handingOver) {
      if (drain.timer === undefined) this.scheduleDrainCheck(drain);
      return;
    }
    if (drain.timer === undefined) return;
    this.clearTimeoutFn(drain.timer);
    drain.timer = undefined;
    drain.remainingMs -= this.now() - drain.startedAt;
  }

  private scheduleDrainCheck(drain: DrainWatch): void {
    drain.startedAt = this.now();
    const timer = this.setTimeoutFn(
      () => {
        const route = this.engineRoute;
        if (route?.ownerEpoch !== drain.ownerEpoch) return;
        this.checkDrain(
          route,
          drain,
          () =>
            this.drain === drain &&
            drain.timer === timer &&
            this.engineRoute === route
        ).catch(reportCoordinatorTaskFailure);
      },
      Math.max(0, drain.remainingMs)
    );
    drain.timer = timer;
  }

  private async checkDrain(
    route: EngineRoute,
    drain: DrainWatch,
    draining: () => boolean
  ): Promise<void> {
    const core = this.coreValue;
    if (!core) return;
    const lockHeld = await this.ownerLockHeld(core.scope, route);
    if (!draining()) return;
    if (!lockHeld) {
      // Its engine closed the database, and the news of it may be on its way,
      // or it died: the two look the same, so this is no sign of damage.
      drain.timer = this.setTimeoutFn(() => {
        if (this.drain === drain && this.engineRoute === route)
          this.endStuckDrain(route, 'draining engine released its lock');
      }, this.heartbeatIntervalMs);
      return;
    }
    drain.checks += 1;
    if (drain.checks < MAX_DRAIN_CHECKS) {
      drain.remainingMs = this.heartbeatTimeoutMs;
      this.scheduleDrainCheck(drain);
      return;
    }
    this.endStuckDrain(route, 'engine drain timed out');
  }

  private endStuckDrain({ tabId, ownerEpoch }: EngineRoute, reason: string) {
    const core = this.coreValue;
    if (!core) return;
    this.recordOwnerLeft(ownerEpoch, {
      outcome: 'error',
      ownerEvent: 'drain-timed-out',
      errorCode: 'timeout',
    });
    this.applyActions(core.drainExpired(tabId, ownerEpoch, reason));
  }

  /** Whether `route`'s engine, or else anyone, holds the owner lock; a failed
   * probe is no sign of a loss. */
  private async ownerLockHeld(
    scope: string,
    route?: EngineRoute
  ): Promise<boolean> {
    try {
      return await this.verifyOwnerLockHeld(
        databaseOwnerLockName(scope),
        route?.ownerLockClientId
      );
    } catch {
      return true;
    }
  }

  /** The engine of a page that is leaving frees its lock, the page frees its
   * own and says goodbye, and these can arrive in any order. Give the rest
   * time. */
  private endUnlockedOwner(scope: string, route: EngineRoute): void {
    // Another build may be done with the database by the time the rest is in.
    const takenBefore = this.ownerLockHeld(scope);
    this.setTimeoutFn(() => {
      this.endSilentOwner(
        route.tabId,
        route.ownerEpoch,
        'engine owner lock was released',
        () => this.engineRoute === route,
        takenBefore
      ).catch(reportCoordinatorTaskFailure);
    }, this.heartbeatIntervalMs);
  }

  /**
   * Ends an owner whose engine went silent. A page that is gone took its engine
   * along, and the news of it may not have arrived yet: that is a page leaving,
   * not an engine failing.
   */
  private async endSilentOwner(
    tabId: string,
    ownerEpoch: number,
    reason: string,
    silent: () => boolean,
    takenBefore?: Promise<boolean>,
    probes = 1
  ): Promise<void> {
    const core = this.coreValue;
    if (!core || !silent()) return;
    let pageGone: boolean;
    try {
      pageGone = !(await this.verifyTabLockHeld(
        tabLivenessLockName(core.scope, tabId)
      ));
    } catch {
      // A failed probe says nothing about the page. Ask again before taking
      // this for an engine that failed.
      if (probes < MAX_PAGE_PROBES) {
        this.setTimeoutFn(() => {
          this.endSilentOwner(
            tabId,
            ownerEpoch,
            reason,
            silent,
            takenBefore,
            probes + 1
          ).catch(reportCoordinatorTaskFailure);
        }, this.heartbeatIntervalMs);
        return;
      }
      pageGone = false;
    }
    // An answer or another failure may have won the race.
    if (!silent()) return;
    if (pageGone) {
      this.loseTab(tabId, 'tab liveness lock was released');
      return;
    }
    const takenOver =
      takenBefore !== undefined &&
      ((await takenBefore) || (await this.ownerLockHeld(core.scope)));
    if (!silent()) return;
    this.failOwner(tabId, ownerEpoch, reason, undefined, undefined, takenOver);
  }

  private acceptHeartbeat(ownerEpoch: number, heartbeatId: number): void {
    if (
      this.pendingHeartbeat?.ownerEpoch !== ownerEpoch ||
      this.pendingHeartbeat.heartbeatId !== heartbeatId
    ) {
      return;
    }
    if (this.heartbeatTimeoutTimer !== undefined) {
      this.clearTimeoutFn(this.heartbeatTimeoutTimer);
      this.heartbeatTimeoutTimer = undefined;
    }
    this.pendingHeartbeat = undefined;
    // One that fails as it opens, or at its first request, is another attempt.
    if (
      this.answeringOwnerEpoch === ownerEpoch ||
      (this.openedAt !== undefined &&
        this.now() - this.openedAt >= RECOVERY_RETRY_MAX_DELAY_MS)
    )
      this.resetRecoveryRetries();
    this.scheduleHeartbeat(ownerEpoch);
  }

  private clearActivationTimer(): void {
    this.activationBudgetHidden = false;
    if (this.activationTimer !== undefined) {
      this.clearTimeoutFn(this.activationTimer);
      this.activationTimer = undefined;
    }
  }

  private clearDrainWatch(): void {
    if (this.drain?.timer !== undefined) this.clearTimeoutFn(this.drain.timer);
    this.drain = undefined;
  }

  private clearHeartbeatTimers(): void {
    if (this.heartbeatIntervalTimer !== undefined) {
      this.clearTimeoutFn(this.heartbeatIntervalTimer);
      this.heartbeatIntervalTimer = undefined;
    }
    if (this.heartbeatTimeoutTimer !== undefined) {
      this.clearTimeoutFn(this.heartbeatTimeoutTimer);
      this.heartbeatTimeoutTimer = undefined;
    }
    this.pendingHeartbeat = undefined;
  }

  private clearEngineWatchdogs(): void {
    this.clearActivationTimer();
    this.clearHeartbeatTimers();
    this.clearDrainWatch();
    this.clearTakeover();
  }

  /**
   * Asks the build that holds the database to hand it over, and keeps asking
   * while the engine retries the lock: the holder may be between owners
   * (draining, parked) and unable to answer the first time. The activation
   * fails closed when the holder keeps the database, or when the engine's own
   * lock budget runs out without an answer.
   */
  private requestTakeover(route: EngineRoute): void {
    if (!this.coreValue || this.takeover?.ownerEpoch === route.ownerEpoch)
      return;
    if (!this.takeoverChannel) {
      this.closeUnavailable(
        route.tabId,
        route.ownerEpoch,
        'no-takeover-channel',
        'another build has live tabs'
      );
      return;
    }
    const takeover: PendingTakeover = {
      tabId: route.tabId,
      ownerEpoch: route.ownerEpoch,
      requestId: `${route.ownerEpoch}:${crypto.randomUUID()}`,
      granted: false,
      timer: undefined,
    };
    this.takeover = takeover;
    this.postTakeoverRequest(takeover);
  }

  private postTakeoverRequest(takeover: PendingTakeover): void {
    const core = this.coreValue;
    if (!core) return;
    takeover.timer = this.setTimeoutFn(() => {
      takeover.timer = undefined;
      this.expireTakeover(takeover).catch(reportCoordinatorTaskFailure);
    }, this.takeoverReplyTimeoutMs);
    this.takeoverChannel?.post({
      takeover: CACHE_TAKEOVER_VERSION,
      kind: 'request',
      scope: core.scope,
      requestId: takeover.requestId,
      buildTime: this.buildTime,
    });
  }

  /**
   * Nobody answered. The unknown liveness lock that prompted the request may
   * belong to a tab of this build that had not registered yet, so look again:
   * once every live tab is known, keep waiting for the engine's own retries.
   * Otherwise ask again; the holder may have been unable to answer.
   */
  private async expireTakeover(takeover: PendingTakeover): Promise<void> {
    if (this.takeover !== takeover || takeover.granted) return;
    const others = await this.otherBuildTabIds();
    if (this.takeover !== takeover || takeover.granted) return;
    if (others?.length === 0) {
      this.clearTakeover();
      return;
    }
    this.postTakeoverRequest(takeover);
  }

  private handleTakeoverMessage(message: CacheTakeoverMessage): void {
    if (message.kind === 'request') {
      this.answerTakeover(message);
      return;
    }
    const takeover = this.takeover;
    if (
      !takeover ||
      takeover.requestId !== message.requestId ||
      takeover.granted
    ) {
      return;
    }
    if (takeover.timer !== undefined) this.clearTimeoutFn(takeover.timer);
    takeover.timer = undefined;
    if (message.decision === 'yield') {
      takeover.granted = true;
      this.telemetry.record({
        name: 'graphql_cache.owner',
        operationCategory: 'lifecycle',
        outcome: 'success',
        ownerEvent: 'takeover-granted',
      });
      return;
    }
    this.closeUnavailable(
      takeover.tabId,
      takeover.ownerEpoch,
      // Another coordinator of this same build keeps it only until it closes.
      message.buildTime !== undefined && message.buildTime <= this.buildTime
        ? 'holder-kept'
        : 'superseded',
      'another build keeps the database'
    );
  }

  /**
   * Only the coordinator whose engine holds the database answers, and it
   * yields only to a strictly newer build, so builds never trade the database
   * back and forth and a reload never lands on an older build. A holder whose
   * engine is still opening or already draining the database answers at once
   * and completes the handover when that engine has settled. An idle
   * coordinator's tabs already run on the network; they move on silently.
   */
  private answerTakeover(request: CacheTakeoverRequest): void {
    const core = this.coreValue;
    if (!core || core.handingOver) return;
    const newer = request.buildTime > this.buildTime;
    const state = core.state;
    const holdsDatabase =
      state.kind === 'active' ||
      state.kind === 'draining' ||
      (state.kind === 'activating' && startupPhaseMayTouchStorage(state.phase));
    if (holdsDatabase) {
      this.takeoverChannel?.post({
        takeover: CACHE_TAKEOVER_VERSION,
        kind: 'reply',
        scope: core.scope,
        requestId: request.requestId,
        decision: newer ? 'yield' : 'keep',
        buildTime: this.buildTime,
      });
    }
    if (!newer) return;
    const actions = core.supersede();
    if (holdsDatabase) {
      this.telemetry.record({
        name: 'graphql_cache.owner',
        operationCategory: 'lifecycle',
        outcome: 'graceful',
        ownerEvent: 'superseded',
      });
    }
    this.applyActions(actions);
  }

  private clearTakeover(): void {
    const takeover = this.takeover;
    this.takeover = undefined;
    if (takeover?.timer !== undefined) this.clearTimeoutFn(takeover.timer);
  }
}
