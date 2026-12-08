import { TaskDependencyRecipeSchema } from '../authority.generated';
import {
  isPeopleContextUpdate,
  isPeopleReferenceRequest,
  isPeopleScope,
  isPeopleSearch,
  isPeopleSqlRequest,
} from '../people/protocol';
import {
  isContactReconcile,
  isContactSnapshotRequest,
} from '../people/sync-protocol';
import {
  type CachePush,
  type CacheRequest,
  type CacheResponse,
  CHANNEL_LIST_ROW_NAME,
  isCachePush,
  isCacheResponse,
  isCacheRevision,
  isStorageGeneration,
  isValidCacheSearchBucket,
  isValidCacheSearchCursor,
  isValidCacheSearchLimit,
  isValidCacheSearchNowMs,
  isValidCacheSearchProfile,
  isValidCacheSearchQuery,
  isValidCalendarCommitArgs,
  isValidCalendarRangeArgs,
  isValidNormalizedRecordKey,
  isValidSyncStartArgs,
  isWorkerMessage,
  MAX_MAIL_THROUGH_ROWS,
  MAX_PROPERTY_SORT_OFFSET_MINUTES,
  MAX_PROPERTY_SORT_RANKS,
  MAX_RECONCILIATION_BASELINE,
  MAX_RECORD_SELECTION_PAGE_SIZE,
  type WorkerMessage,
} from '../protocol';
import {
  CACHE_UNAVAILABLE_REASONS,
  type CacheUnavailableReason,
} from '../telemetry';

export { isCachePush, isCacheResponse, isWorkerMessage };

function isPeopleTraceparent(value: unknown): boolean {
  return (
    value === undefined ||
    (typeof value === 'string' &&
      /^00-[0-9a-f]{32}-[0-9a-f]{16}-[0-9a-f]{2}$/.test(value))
  );
}

/** Version of the topology envelope and routed cache RPC surface. */
export const CACHE_COORDINATOR_PROTOCOL_VERSION = 19 as const;
/**
 * Startup phases in order. The engine may touch storage only in
 * `opening-database`, which begins once it holds the database owner lock. It
 * never queues for that lock: while another context holds it, the engine
 * retries briefly and then gives up without touching storage.
 */
export type EngineStartupPhase =
  | 'loading-assets'
  | 'awaiting-owner-lock'
  | 'opening-database';

export const ENGINE_STARTUP_PHASES: readonly EngineStartupPhase[] = [
  'loading-assets',
  'awaiting-owner-lock',
  'opening-database',
];

/** Waiting queues reads without a deadline; blocked permits read-only fallback. */
export type CacheReadState = 'ready' | 'waiting' | 'blocked';

export type OwnerEpoch = number;
export type RouteId = number;
export type DatabaseAction = 'open-existing' | 'wipe-before-open';
export type DatabaseActionProof = 'opened-existing' | 'wiped-before-open';
export type EngineOpenOutcome =
  | 'opened-existing'
  | 'opened-new'
  | 'reset-incompatible'
  | 'reset-corrupt'
  | 'reset-storage-uncertain';
/** `preserved`: every mutation queued before an engine opened is still queued
 * under its own ID, even if that engine's storage was reset. */
export type CacheQueueState = 'preserved' | 'reset';
export type EngineFatalCode = 'storage-reset-required' | 'runtime-failure';
/** `storage-busy`: another context kept the database files open through the
 * engine's bounded wait. An open changed nothing; a wipe may have removed one
 * file, so the coordinator keeps the attempt's database action. */
export type ActivationFailureCode =
  | 'initialization-failed'
  | 'recovery-open-failed'
  | 'storage-busy';

export type TabToCoordinatorEnvelope =
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'tab-visibility';
      tabId: string;
      visible: boolean;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'register-tab';
      scope: string;
      tabId: string;
      livenessLockName: string;
      visible: boolean;
      hotCapacity?: number;
      /** When the page's app build was made, in ms since the epoch; 0 if
       * unstamped. A newer build takes the database over from an older one. */
      buildTime: number;
      /** Of the coordinator name the page connected to; 0 if absent. */
      generation?: number;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'cache-request';
      tabId: string;
      request: CacheRequest;
    }
  | {
      /** Asks for a `pong`, to tell a lost connection from a slow engine. */
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'ping';
      tabId: string;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'attach-engine-port';
      tabId: string;
      ownerEpoch: OwnerEpoch;
      enginePort: MessagePort;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'graceful-departure';
      tabId: string;
      ownerEpoch: OwnerEpoch;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'navigation-departure';
      tabId: string;
      ownerEpoch: OwnerEpoch;
      reason: string;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'engine-lost';
      tabId: string;
      ownerEpoch: OwnerEpoch;
      reason: string;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'disconnect-tab';
      tabId: string;
      reason: string;
    };

export type CoordinatorToTabEnvelope =
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'cache-read-availability';
      /** Zero is valid only for an initially parked scope with no engine yet. */
      ownerEpoch: OwnerEpoch;
      state: CacheReadState;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'registered';
      tabId: string;
      /** Another visible tab's engine is starting or running as this tab
       * joins, so this tab is not about to own the cache. */
      ownerElsewhere?: true;
      /** Held for the coordinator's life: free means it is gone. */
      coordinatorLockName?: string;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'become-owner';
      scope: string;
      tabId: string;
      ownerEpoch: OwnerEpoch;
      databaseAction: DatabaseAction;
      ownerLockName: string;
      hotCapacity?: number;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'cache-message';
      message: WorkerMessage;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'terminate-engine';
      tabId: string;
      ownerEpoch: OwnerEpoch;
      reason: string;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'retire-complete';
      tabId: string;
      ownerEpoch: OwnerEpoch;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'engine-startup';
      ownerEpoch: OwnerEpoch;
      phase: EngineStartupPhase;
      databaseAction: DatabaseAction;
      timeoutMs: number;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'engine-replaced';
      ownerEpoch: OwnerEpoch;
      /** Whether this engine reopened durable data or created/reset it. */
      openOutcome: EngineOpenOutcome;
      queue: CacheQueueState;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'protocol-error';
      error: string;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'pong';
    }
  | {
      /** The coordinator dropped this page; it may register again. */
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'connection-closed';
      reason: string;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      /** Nothing can open the database for now; requests are refused until an
       * engine does. */
      kind: 'cache-unavailable';
      reason: string;
      unavailableReason: CacheUnavailableReason;
    }
  | {
      /** A newer app build took the database over. The page stops using the
       * cache and reloads into that build. */
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'cache-superseded';
      reason: string;
    }
  | {
      /** No other build has live tabs, so the owner may delete stale databases. */
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'remove-stale-databases';
      tabId: string;
      ownerEpoch: OwnerEpoch;
    };

export type PageToEngineEnvelope = {
  coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
  kind: 'activate-engine';
  scope: string;
  tabId: string;
  ownerEpoch: OwnerEpoch;
  databaseAction: DatabaseAction;
  ownerLockName: string;
  hotCapacity?: number;
};

export type CoordinatorToEngineEnvelope =
  | {
      /** Storage grant, sent only after `owner-lock-acquired`. */
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'open-engine';
      ownerEpoch: OwnerEpoch;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'engine-request';
      ownerEpoch: OwnerEpoch;
      routeId: RouteId;
      request: CacheRequest;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'drain-engine';
      ownerEpoch: OwnerEpoch;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'heartbeat';
      ownerEpoch: OwnerEpoch;
      heartbeatId: number;
    };

export type EngineToCoordinatorEnvelope =
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'engine-assets-ready';
      tabId: string;
      ownerEpoch: OwnerEpoch;
    }
  | {
      /** Holds the owner lock, has not touched storage, awaits `open-engine`. */
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'owner-lock-acquired';
      tabId: string;
      ownerEpoch: OwnerEpoch;
    }
  | {
      /** The owner lock was held elsewhere on this attempt; retrying. */
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'owner-lock-busy';
      tabId: string;
      ownerEpoch: OwnerEpoch;
    }
  | {
      /** Gave up on the owner lock without touching storage. */
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'owner-lock-unavailable';
      tabId: string;
      ownerEpoch: OwnerEpoch;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'engine-ready';
      tabId: string;
      ownerEpoch: OwnerEpoch;
      ownerLockName: string;
      ownerLockHeld: true;
      /** The engine's own client in the browser's list of locks. */
      ownerLockClientId?: string;
      databaseActionProof: DatabaseActionProof;
      openOutcome: EngineOpenOutcome;
      queue: CacheQueueState;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'engine-response';
      ownerEpoch: OwnerEpoch;
      routeId: RouteId;
      response: CacheResponse;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'engine-push';
      ownerEpoch: OwnerEpoch;
      push: CachePush;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'engine-drained';
      tabId: string;
      ownerEpoch: OwnerEpoch;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'engine-fatal';
      tabId: string;
      ownerEpoch: OwnerEpoch;
      reason: string;
      fatalCode: EngineFatalCode;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'activation-failed';
      tabId: string;
      ownerEpoch: OwnerEpoch;
      reason: string;
      failureCode: ActivationFailureCode;
    }
  | {
      coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
      kind: 'heartbeat-ack';
      ownerEpoch: OwnerEpoch;
      heartbeatId: number;
    };

/** Starts a disposable worker that deletes this scope's stale databases. */
export type PageToCleanupEnvelope = {
  coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
  kind: 'remove-stale-databases';
  scope: string;
};

/** Tally from a stale-database cleanup worker. */
export type CleanupToPageEnvelope = {
  coordinatorVersion: typeof CACHE_COORDINATOR_PROTOCOL_VERSION;
  kind: 'stale-databases-removed';
  removed: number;
  inUse: number;
  keptWithQueuedMutations: number;
  /** Cleanup stopped at an error; remaining databases wait for a later run. */
  failed: boolean;
};

export type EnvelopeValidation<T> =
  | { ok: true; value: T }
  | { ok: false; error: string };

type UnknownRecord = Record<string, unknown>;

const fail = <T>(error: string): EnvelopeValidation<T> => ({
  ok: false,
  error,
});

const pass = <T>(value: T): EnvelopeValidation<T> => ({ ok: true, value });

const isRecord = (value: unknown): value is UnknownRecord =>
  typeof value === 'object' && value !== null && !Array.isArray(value);

const isString = (value: unknown): value is string => typeof value === 'string';

const isNonEmptyString = (value: unknown): value is string =>
  isString(value) && value.length > 0;

const isOptionalString = (value: unknown): value is string | undefined =>
  value === undefined || isString(value);

const isSafeInteger = (value: unknown): value is number =>
  Number.isSafeInteger(value);

const isSafeNonNegativeInteger = (value: unknown): value is number =>
  isSafeInteger(value) && (value as number) >= 0;

const isPositiveInteger = (value: unknown): value is number =>
  Number.isSafeInteger(value) && (value as number) > 0;

const isOptionalPositiveInteger = (
  value: unknown
): value is number | undefined =>
  value === undefined || isPositiveInteger(value);

const isStringArray = (value: unknown): value is string[] =>
  Array.isArray(value) && value.every(isString);

const hasOwn = (record: UnknownRecord, key: string): boolean =>
  Object.hasOwn(record, key);

const hasOnlyKeys = (record: UnknownRecord, keys: readonly string[]): boolean =>
  Object.keys(record).every((key) => keys.includes(key));

const hasVersion = (record: UnknownRecord): boolean =>
  record.coordinatorVersion === CACHE_COORDINATOR_PROTOCOL_VERSION;

const isDatabaseAction = (value: unknown): value is DatabaseAction =>
  value === 'open-existing' || value === 'wipe-before-open';

const isEngineStartupPhase = (value: unknown): value is EngineStartupPhase =>
  ENGINE_STARTUP_PHASES.includes(value as EngineStartupPhase);

const isDatabaseActionProof = (value: unknown): value is DatabaseActionProof =>
  value === 'opened-existing' || value === 'wiped-before-open';

const isEngineOpenOutcome = (value: unknown): value is EngineOpenOutcome =>
  typeof value === 'string' &&
  [
    'opened-existing',
    'opened-new',
    'reset-incompatible',
    'reset-corrupt',
    'reset-storage-uncertain',
  ].includes(value);

const isCacheQueueState = (value: unknown): value is CacheQueueState =>
  value === 'preserved' || value === 'reset';

const isEngineFatalCode = (value: unknown): value is EngineFatalCode =>
  value === 'storage-reset-required' || value === 'runtime-failure';

const isActivationFailureCode = (
  value: unknown
): value is ActivationFailureCode =>
  value === 'initialization-failed' ||
  value === 'recovery-open-failed' ||
  value === 'storage-busy';

const isOptionalRecord = (
  value: unknown
): value is Record<string, unknown> | undefined =>
  value === undefined || isRecord(value);

const isMessagePort = (value: unknown): value is MessagePort =>
  typeof value === 'object' &&
  value !== null &&
  'postMessage' in value &&
  typeof value.postMessage === 'function' &&
  'close' in value &&
  typeof value.close === 'function' &&
  'start' in value &&
  typeof value.start === 'function';

const isPath = (value: unknown): boolean =>
  Array.isArray(value) &&
  value.every(
    (segment) =>
      isRecord(segment) &&
      hasOnlyKeys(segment, ['field']) &&
      isString(segment.field)
  );

const isEntityResolvers = (value: unknown): boolean =>
  value === undefined ||
  (Array.isArray(value) &&
    value.every(
      (resolver) =>
        isRecord(resolver) &&
        isString(resolver.parentType) &&
        isString(resolver.fieldName) &&
        isString(resolver.targetType) &&
        isStringArray(resolver.argumentPath)
    ));

const isWriteRegistration = (value: unknown): boolean =>
  value === undefined ||
  (isRecord(value) &&
    hasOnlyKeys(value, ['opId', 'entityResolvers']) &&
    isNonEmptyString(value.opId) &&
    isEntityResolvers(value.entityResolvers));

const isUuidString = (value: unknown): value is string =>
  typeof value === 'string' &&
  /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i.test(value);

const isPropertySort = (value: unknown): boolean => {
  if (!isRecord(value)) return false;
  if (value.kind === 'date')
    return (
      hasOnlyKeys(value, ['kind', 'definitionId', 'offsetMinutes']) &&
      isUuidString(value.definitionId) &&
      isSafeInteger(value.offsetMinutes) &&
      Math.abs(value.offsetMinutes) <= MAX_PROPERTY_SORT_OFFSET_MINUTES
    );
  return (
    value.kind === 'option' &&
    hasOnlyKeys(value, ['kind', 'definitionId', 'ranks']) &&
    isUuidString(value.definitionId) &&
    Array.isArray(value.ranks) &&
    value.ranks.length <= MAX_PROPERTY_SORT_RANKS &&
    value.ranks.every(
      (rank) =>
        isRecord(rank) &&
        hasOnlyKeys(rank, ['optionId', 'rank']) &&
        isUuidString(rank.optionId) &&
        isSafeInteger(rank.rank)
    )
  );
};

/** A sort method, with the property a `PROPERTY` sort names and nothing else. */
const isEntityFilterSort = (request: UnknownRecord): boolean =>
  request.propertySort === undefined
    ? ['CREATED_AT', 'UPDATED_AT', 'VIEWED_AT', 'VIEWED_UPDATED'].includes(
        request.sortMethod as string
      )
    : request.sortMethod === 'PROPERTY' &&
      request.mail === undefined &&
      isPropertySort(request.propertySort);

const isSearchRequest = (value: unknown): boolean => {
  if (!isRecord(value)) return false;
  return (
    hasOnlyKeys(value, [
      'profile',
      'buckets',
      'query',
      'cursor',
      'limit',
      'nowMs',
    ]) &&
    isValidCacheSearchProfile(value.profile) &&
    Array.isArray(value.buckets) &&
    value.buckets.every(isValidCacheSearchBucket) &&
    isValidCacheSearchQuery(value.query) &&
    isValidCacheSearchLimit(value.limit) &&
    isValidCacheSearchNowMs(value.nowMs) &&
    (value.cursor === undefined || isValidCacheSearchCursor(value.cursor))
  );
};

const commonRequest = (record: UnknownRecord): boolean =>
  isSafeNonNegativeInteger(record.id) && isNonEmptyString(record.kind);

/** Strictly validates a cache RPC request nested in a coordinator envelope. */
export function isCacheRequest(value: unknown): value is CacheRequest {
  if (!isRecord(value) || !commonRequest(value)) return false;
  if (Object.hasOwn(value, 'generation')) {
    const { generation, ...request } = value;
    return (
      (generation === undefined ||
        (typeof generation === 'string' &&
          /^[0-9a-f-]{36}$/.test(generation))) &&
      isCacheRequest(request)
    );
  }
  switch (value.kind) {
    case 'current-authority':
      return (
        hasOnlyKeys(value, ['id', 'kind', 'identity', 'traceparent']) &&
        isPeopleTraceparent(value.traceparent) &&
        isNonEmptyString(value.identity)
      );
    case 'transition-authority':
      return (
        hasOnlyKeys(value, [
          'id',
          'kind',
          'identity',
          'expected',
          'policy',
          'traceparent',
        ]) &&
        isPeopleTraceparent(value.traceparent) &&
        isNonEmptyString(value.identity) &&
        isNonEmptyString(value.policy) &&
        typeof value.expected === 'string' &&
        /^[0-9a-f-]{36}$/.test(value.expected)
      );
    case 'init':
      return (
        hasOnlyKeys(value, ['id', 'kind', 'scope', 'hotCapacity']) &&
        isNonEmptyString(value.scope) &&
        isOptionalPositiveInteger(value.hotCapacity)
      );
    case 'current-revision':
    case 'current-storage-generation':
    case 'inspect-mutations':
      return hasOnlyKeys(value, ['id', 'kind']);
    case 'read':
      return (
        hasOnlyKeys(value, [
          'id',
          'kind',
          'opId',
          'query',
          'operationName',
          'variables',
          'priority',
          'entityResolvers',
          'watch',
        ]) &&
        isOptionalString(value.opId) &&
        isString(value.query) &&
        isOptionalString(value.operationName) &&
        isOptionalRecord(value.variables) &&
        (value.priority === undefined || value.priority === 'user-visible') &&
        isEntityResolvers(value.entityResolvers) &&
        (value.watch === undefined ||
          (isRecord(value.watch) &&
            isNonEmptyString(value.opId) &&
            hasOnlyKeys(value.watch, ['since']) &&
            (value.watch.since === undefined ||
              isCacheRevision(value.watch.since))))
      );
    case 'write':
      return (
        hasOnlyKeys(value, [
          'id',
          'kind',
          'originOpId',
          'registration',
          'query',
          'operationName',
          'variables',
          'data',
          'identity',
        ]) &&
        isOptionalString(value.originOpId) &&
        isWriteRegistration(value.registration) &&
        isString(value.query) &&
        isOptionalString(value.operationName) &&
        isOptionalRecord(value.variables) &&
        hasOwn(value, 'data') &&
        isOptionalString(value.identity)
      );
    case 'hydrate':
      return (
        (value.hydrationScope === undefined ||
          (isRecord(value.hydrationScope) &&
            hasOnlyKeys(value.hydrationScope, [
              'storageGeneration',
              'identity',
              'contactFence',
            ]) &&
            isNonEmptyString(value.hydrationScope.identity) &&
            isStorageGeneration(value.hydrationScope.storageGeneration) &&
            (value.hydrationScope.contactFence == null ||
              isStorageGeneration(value.hydrationScope.contactFence)))) &&
        hasOnlyKeys(value, [
          'hydrationScope',
          'id',
          'kind',
          'query',
          'operationName',
          'variables',
          'data',
          'identity',
        ]) &&
        isString(value.query) &&
        isOptionalString(value.operationName) &&
        isOptionalRecord(value.variables) &&
        hasOwn(value, 'data') &&
        isOptionalString(value.identity)
      );
    case 'enqueue-optimistic-mutation':
      return (
        hasOnlyKeys(value, [
          'id',
          'kind',
          'originOpId',
          'uuid',
          'query',
          'operationName',
          'variables',
          'data',
          'linkPatches',
          'revalidations',
          'identityBindings',
          'uncertainCalendarEventKeys',
          'clientMetadata',
          'taskDependencyRecipe',
          'createdAtMs',
          'owner',
          'nowMs',
          'leaseExpiresAtMs',
        ]) &&
        (value.taskDependencyRecipe === undefined ||
          TaskDependencyRecipeSchema.safeParse(value.taskDependencyRecipe)
            .success) &&
        (value.uncertainCalendarEventKeys === undefined ||
          (Array.isArray(value.uncertainCalendarEventKeys) &&
            value.uncertainCalendarEventKeys.length <= 256 &&
            value.uncertainCalendarEventKeys.every(
              isValidNormalizedRecordKey
            ))) &&
        isOptionalString(value.originOpId) &&
        isString(value.uuid) &&
        isString(value.query) &&
        isOptionalString(value.operationName) &&
        isOptionalRecord(value.variables) &&
        hasOwn(value, 'data') &&
        (value.linkPatches === undefined || Array.isArray(value.linkPatches)) &&
        (value.revalidations === undefined ||
          Array.isArray(value.revalidations)) &&
        isOptionalRecord(value.clientMetadata) &&
        (value.identityBindings === undefined ||
          (Array.isArray(value.identityBindings) &&
            value.identityBindings.length <= 32 &&
            value.identityBindings.every(
              (binding) =>
                isRecord(binding) &&
                hasOnlyKeys(binding, [
                  'localKey',
                  'responsePath',
                  'referenceFields',
                  'revalidationVariables',
                  'deleteRecord',
                ]) &&
                (binding.deleteRecord === undefined ||
                  typeof binding.deleteRecord === 'boolean') &&
                isValidNormalizedRecordKey(binding.localKey) &&
                Array.isArray(binding.responsePath) &&
                binding.responsePath.length <= 16 &&
                binding.responsePath.every(isString) &&
                (binding.referenceFields === undefined ||
                  (Array.isArray(binding.referenceFields) &&
                    binding.referenceFields.every(isString))) &&
                (binding.revalidationVariables === undefined ||
                  (Array.isArray(binding.revalidationVariables) &&
                    binding.revalidationVariables.every(isString)))
            ))) &&
        isSafeNonNegativeInteger(value.createdAtMs) &&
        isString(value.owner) &&
        isSafeNonNegativeInteger(value.nowMs) &&
        isSafeNonNegativeInteger(value.leaseExpiresAtMs)
      );
    case 'claim-next-mutation':
      return (
        hasOnlyKeys(value, [
          'id',
          'kind',
          'owner',
          'nowMs',
          'leaseExpiresAtMs',
        ]) &&
        isString(value.owner) &&
        isSafeNonNegativeInteger(value.nowMs) &&
        isSafeNonNegativeInteger(value.leaseExpiresAtMs)
      );
    case 'defer-optimistic-write':
      return (
        hasOnlyKeys(value, [
          'id',
          'kind',
          'transactionId',
          'leaseOwner',
          'leaseGeneration',
          'nextAttemptAtMs',
          'error',
          'serverFailure',
        ]) &&
        isString(value.transactionId) &&
        isString(value.leaseOwner) &&
        isString(value.leaseGeneration) &&
        isSafeNonNegativeInteger(value.nextAttemptAtMs) &&
        isString(value.error) &&
        (value.serverFailure === undefined ||
          typeof value.serverFailure === 'boolean')
      );
    case 'commit-optimistic-write':
      return (
        hasOnlyKeys(value, [
          'id',
          'kind',
          'transactionId',
          'leaseOwner',
          'leaseGeneration',
          'query',
          'operationName',
          'variables',
          'data',
        ]) &&
        isString(value.transactionId) &&
        isString(value.leaseOwner) &&
        isString(value.leaseGeneration) &&
        isString(value.query) &&
        isOptionalString(value.operationName) &&
        isOptionalRecord(value.variables) &&
        hasOwn(value, 'data')
      );
    case 'rollback-optimistic-write':
      return (
        hasOnlyKeys(value, [
          'id',
          'kind',
          'transactionId',
          'leaseOwner',
          'leaseGeneration',
          'error',
          'errorCode',
        ]) &&
        isString(value.transactionId) &&
        isString(value.leaseOwner) &&
        isString(value.leaseGeneration) &&
        isString(value.error) &&
        isOptionalString(value.errorCode)
      );
    case 'read-records-by-keys':
      return (
        hasOnlyKeys(value, [
          'id',
          'kind',
          'document',
          'fragmentName',
          'keys',
          'priority',
        ]) &&
        (value.priority === undefined || value.priority === 'typed-search') &&
        isString(value.document) &&
        isString(value.fragmentName) &&
        Array.isArray(value.keys) &&
        value.keys.length <= MAX_RECORD_SELECTION_PAGE_SIZE &&
        value.keys.every(isValidNormalizedRecordKey)
      );
    case 'contact-snapshot':
      return (
        hasOnlyKeys(value, ['id', 'kind', 'request', 'traceparent']) &&
        isContactSnapshotRequest(value.request) &&
        isPeopleTraceparent(value.traceparent)
      );
    case 'contact-reconcile':
      return (
        hasOnlyKeys(value, ['id', 'kind', 'request', 'traceparent']) &&
        isContactReconcile(value.request) &&
        isPeopleTraceparent(value.traceparent)
      );
    case 'people-sql':
      return (
        hasOnlyKeys(value, ['id', 'kind', 'request', 'traceparent']) &&
        isPeopleSqlRequest(value.request) &&
        isPeopleTraceparent(value.traceparent)
      );
    case 'people-references':
      return (
        hasOnlyKeys(value, ['id', 'kind', 'request', 'traceparent']) &&
        isPeopleReferenceRequest(value.request) &&
        isPeopleTraceparent(value.traceparent)
      );
    case 'people-context':
      return (
        hasOnlyKeys(value, ['id', 'kind', 'scope', 'traceparent']) &&
        isPeopleScope(value.scope) &&
        isPeopleTraceparent(value.traceparent)
      );
    case 'people-update':
      return (
        hasOnlyKeys(value, ['id', 'kind', 'update', 'traceparent']) &&
        isPeopleContextUpdate(value.update) &&
        isPeopleTraceparent(value.traceparent)
      );
    case 'people-search':
      return (
        hasOnlyKeys(value, ['id', 'kind', 'request', 'traceparent']) &&
        isPeopleSearch(value.request) &&
        isPeopleTraceparent(value.traceparent)
      );
    case 'search':
      return (
        hasOnlyKeys(value, ['id', 'kind', 'request']) &&
        isSearchRequest(value.request)
      );
    case 'entity-filter': {
      const request = value.request;
      // A Mail read through a position takes `limit` as its fewest rows.
      const through =
        isRecord(request) && isRecord(request.mail)
          ? request.mail.through
          : undefined;
      return (
        hasOnlyKeys(value, ['id', 'kind', 'request', 'priority']) &&
        isRecord(request) &&
        // A live query registers a view, so it never runs ahead of the fences.
        (value.priority === undefined ||
          (value.priority === 'typed-search' &&
            request.liveQuery === undefined)) &&
        hasOnlyKeys(request, [
          'filters',
          'sortMethod',
          'sortDirection',
          'limit',
          'baseline',
          'mail',
          'liveQuery',
          'propertySort',
        ]) &&
        isRecord(request.filters) &&
        isEntityFilterSort(request) &&
        (request.sortDirection === 'ASC' || request.sortDirection === 'DESC') &&
        (through === undefined
          ? isValidCacheSearchLimit(request.limit)
          : Number.isSafeInteger(request.limit) &&
            (request.limit as number) >= 1 &&
            (request.limit as number) <= MAX_MAIL_THROUGH_ROWS) &&
        (request.liveQuery === undefined ||
          (isRecord(request.liveQuery) &&
            hasOnlyKeys(request.liveQuery, [
              'id',
              'document',
              'fragmentName',
              'since',
              'release',
              'row',
            ]) &&
            typeof request.liveQuery.id === 'string' &&
            request.liveQuery.id.length > 0 &&
            request.liveQuery.id.length <= 128 &&
            typeof request.liveQuery.document === 'string' &&
            request.liveQuery.document.length > 0 &&
            typeof request.liveQuery.fragmentName === 'string' &&
            request.liveQuery.fragmentName.length > 0 &&
            (request.liveQuery.since === undefined ||
              isCacheRevision(request.liveQuery.since)) &&
            (request.liveQuery.release === undefined ||
              typeof request.liveQuery.release === 'boolean') &&
            (request.liveQuery.row === undefined ||
              request.liveQuery.row === CHANNEL_LIST_ROW_NAME) &&
            request.mail === undefined &&
            request.baseline !== undefined)) &&
        (request.mail === undefined ||
          (isRecord(request.mail) &&
            hasOnlyKeys(request.mail, ['view', 'cursor', 'through']) &&
            ['ALL', 'INBOX', 'DRAFTS', 'SENT'].includes(
              request.mail.view as string
            ) &&
            (through === undefined
              ? (request.limit as number) < 500
              : request.mail.cursor === undefined &&
                typeof through === 'string' &&
                through.length <= 4096) &&
            (request.baseline === undefined ||
              request.mail.cursor === undefined) &&
            (request.mail.cursor === undefined ||
              (typeof request.mail.cursor === 'string' &&
                request.mail.cursor.length <= 4096)))) &&
        (request.baseline === undefined ||
          (Array.isArray(request.baseline) &&
            request.baseline.length <= MAX_RECONCILIATION_BASELINE &&
            request.baseline.every(
              (entry) =>
                isRecord(entry) &&
                hasOnlyKeys(entry, ['key', 'sortTimestamp', 'sortPrimary']) &&
                isValidNormalizedRecordKey(entry.key) &&
                typeof entry.sortTimestamp === 'string' &&
                entry.sortTimestamp.length <= 64 &&
                (entry.sortPrimary === undefined ||
                  (request.propertySort !== undefined &&
                    isSafeInteger(entry.sortPrimary)))
            )))
      );
    }
    case 'calendar-range':
      return (
        hasOnlyKeys(value, ['id', 'kind', 'request']) &&
        isValidCalendarRangeArgs(value.request)
      );
    case 'calendar-commit':
      return (
        hasOnlyKeys(value, ['id', 'kind', 'commit']) &&
        isValidCalendarCommitArgs(value.commit)
      );
    case 'inspect-query':
      return (
        hasOnlyKeys(value, [
          'id',
          'kind',
          'query',
          'operationName',
          'path',
          'variableFilters',
        ]) &&
        isString(value.query) &&
        isOptionalString(value.operationName) &&
        isPath(value.path) &&
        (value.variableFilters === undefined ||
          (Array.isArray(value.variableFilters) &&
            value.variableFilters.every(isRecord)))
      );
    case 'inspect-query-variants':
      return (
        hasOnlyKeys(value, ['id', 'kind', 'query', 'operationName', 'path']) &&
        isString(value.query) &&
        isOptionalString(value.operationName) &&
        isPath(value.path)
      );
    case 'teardown':
      return hasOnlyKeys(value, ['id', 'kind', 'opId']) && isString(value.opId);
    case 'invalidate':
    case 'delete-records':
    case 'sync-fence':
      return (
        hasOnlyKeys(value, ['id', 'kind', 'keys']) && isStringArray(value.keys)
      );
    case 'clear':
    case 'sync-lanes':
      return hasOnlyKeys(value, ['id', 'kind']);
    case 'sync-stop':
      return (
        hasOnlyKeys(value, ['id', 'kind', 'run']) &&
        isOptionalPositiveInteger(value.run)
      );
    case 'sync-start':
      return (
        hasOnlyKeys(value, ['id', 'kind', 'args']) &&
        isValidSyncStartArgs(value.args)
      );
    default:
      return false;
  }
}

/** Validates an untrusted page-to-coordinator message. */
export function validateTabToCoordinatorEnvelope(
  value: unknown
): EnvelopeValidation<TabToCoordinatorEnvelope> {
  if (!isRecord(value) || !hasVersion(value) || !isString(value.kind)) {
    return fail('invalid coordinator envelope header');
  }
  if (
    value.coordinatorVersion !== CACHE_COORDINATOR_PROTOCOL_VERSION ||
    !isNonEmptyString(value.tabId)
  )
    return fail('invalid coordinator tab identity');
  if (value.kind === 'tab-visibility') {
    return hasOnlyKeys(value, [
      'coordinatorVersion',
      'kind',
      'tabId',
      'visible',
    ]) && typeof value.visible === 'boolean'
      ? pass({
          coordinatorVersion: CACHE_COORDINATOR_PROTOCOL_VERSION,
          kind: 'tab-visibility',
          tabId: value.tabId,
          visible: value.visible,
        })
      : fail('invalid tab-visibility coordinator envelope');
  }

  switch (value.kind) {
    case 'register-tab':
      if (
        hasOnlyKeys(value, [
          'coordinatorVersion',
          'kind',
          'scope',
          'tabId',
          'livenessLockName',
          'visible',
          'hotCapacity',
          'buildTime',
          'generation',
        ]) &&
        isNonEmptyString(value.scope) &&
        isNonEmptyString(value.livenessLockName) &&
        typeof value.visible === 'boolean' &&
        isOptionalPositiveInteger(value.hotCapacity) &&
        isSafeNonNegativeInteger(value.buildTime) &&
        (value.generation === undefined ||
          isSafeNonNegativeInteger(value.generation))
      ) {
        return pass(value as TabToCoordinatorEnvelope);
      }
      break;
    case 'cache-request':
      if (
        hasOnlyKeys(value, [
          'coordinatorVersion',
          'kind',
          'tabId',
          'request',
        ]) &&
        isCacheRequest(value.request)
      ) {
        return pass(value as TabToCoordinatorEnvelope);
      }
      break;
    case 'attach-engine-port':
      if (
        hasOnlyKeys(value, [
          'coordinatorVersion',
          'kind',
          'tabId',
          'ownerEpoch',
          'enginePort',
        ]) &&
        isPositiveInteger(value.ownerEpoch) &&
        isMessagePort(value.enginePort)
      ) {
        return pass(value as TabToCoordinatorEnvelope);
      }
      break;
    case 'graceful-departure':
      if (
        hasOnlyKeys(value, [
          'coordinatorVersion',
          'kind',
          'tabId',
          'ownerEpoch',
        ]) &&
        isPositiveInteger(value.ownerEpoch)
      ) {
        return pass(value as TabToCoordinatorEnvelope);
      }
      break;
    case 'navigation-departure':
      if (
        hasOnlyKeys(value, [
          'coordinatorVersion',
          'kind',
          'tabId',
          'ownerEpoch',
          'reason',
        ]) &&
        isPositiveInteger(value.ownerEpoch) &&
        isNonEmptyString(value.reason)
      ) {
        return pass(value as TabToCoordinatorEnvelope);
      }
      break;
    case 'engine-lost':
      if (
        hasOnlyKeys(value, [
          'coordinatorVersion',
          'kind',
          'tabId',
          'ownerEpoch',
          'reason',
        ]) &&
        isPositiveInteger(value.ownerEpoch) &&
        isNonEmptyString(value.reason)
      ) {
        return pass(value as TabToCoordinatorEnvelope);
      }
      break;
    case 'ping':
      if (hasOnlyKeys(value, ['coordinatorVersion', 'kind', 'tabId'])) {
        return pass(value as TabToCoordinatorEnvelope);
      }
      break;
    case 'disconnect-tab':
      if (
        hasOnlyKeys(value, ['coordinatorVersion', 'kind', 'tabId', 'reason']) &&
        isNonEmptyString(value.reason)
      ) {
        return pass(value as TabToCoordinatorEnvelope);
      }
      break;
  }
  return fail(`invalid ${value.kind} coordinator envelope`);
}

/** Validates an untrusted coordinator-to-page message. */
export function validateCoordinatorToTabEnvelope(
  value: unknown
): EnvelopeValidation<CoordinatorToTabEnvelope> {
  if (!isRecord(value) || !hasVersion(value) || !isString(value.kind)) {
    return fail('invalid coordinator envelope header');
  }
  if (value.kind === 'cache-read-availability') {
    return hasOnlyKeys(value, [
      'coordinatorVersion',
      'kind',
      'ownerEpoch',
      'state',
    ]) &&
      isSafeNonNegativeInteger(value.ownerEpoch) &&
      (value.state === 'waiting' ||
        value.state === 'blocked' ||
        value.state === 'ready') &&
      (value.ownerEpoch > 0 || value.state === 'waiting')
      ? pass({
          coordinatorVersion: CACHE_COORDINATOR_PROTOCOL_VERSION,
          kind: 'cache-read-availability',
          ownerEpoch: value.ownerEpoch,
          state: value.state,
        })
      : fail('invalid cache-read-availability coordinator envelope');
  }
  switch (value.kind) {
    case 'registered':
      if (
        hasOnlyKeys(value, [
          'coordinatorVersion',
          'kind',
          'tabId',
          'ownerElsewhere',
          'coordinatorLockName',
        ]) &&
        isNonEmptyString(value.tabId) &&
        (value.ownerElsewhere === undefined || value.ownerElsewhere === true) &&
        (value.coordinatorLockName === undefined ||
          isNonEmptyString(value.coordinatorLockName))
      ) {
        return pass(value as CoordinatorToTabEnvelope);
      }
      break;
    case 'become-owner':
      if (
        hasOnlyKeys(value, [
          'coordinatorVersion',
          'kind',
          'scope',
          'tabId',
          'ownerEpoch',
          'databaseAction',
          'ownerLockName',
          'hotCapacity',
        ]) &&
        isNonEmptyString(value.scope) &&
        isNonEmptyString(value.tabId) &&
        isPositiveInteger(value.ownerEpoch) &&
        isDatabaseAction(value.databaseAction) &&
        isNonEmptyString(value.ownerLockName) &&
        isOptionalPositiveInteger(value.hotCapacity)
      ) {
        return pass(value as CoordinatorToTabEnvelope);
      }
      break;
    case 'cache-message':
      if (
        hasOnlyKeys(value, ['coordinatorVersion', 'kind', 'message']) &&
        isWorkerMessage(value.message)
      ) {
        return pass(value as CoordinatorToTabEnvelope);
      }
      break;
    case 'terminate-engine':
      if (
        hasOnlyKeys(value, [
          'coordinatorVersion',
          'kind',
          'tabId',
          'ownerEpoch',
          'reason',
        ]) &&
        isNonEmptyString(value.tabId) &&
        isPositiveInteger(value.ownerEpoch) &&
        isNonEmptyString(value.reason)
      ) {
        return pass(value as CoordinatorToTabEnvelope);
      }
      break;
    case 'retire-complete':
      if (
        hasOnlyKeys(value, [
          'coordinatorVersion',
          'kind',
          'tabId',
          'ownerEpoch',
        ]) &&
        isNonEmptyString(value.tabId) &&
        isPositiveInteger(value.ownerEpoch)
      ) {
        return pass(value as CoordinatorToTabEnvelope);
      }
      break;
    case 'engine-startup':
      if (
        hasOnlyKeys(value, [
          'coordinatorVersion',
          'kind',
          'ownerEpoch',
          'phase',
          'databaseAction',
          'timeoutMs',
        ]) &&
        isPositiveInteger(value.ownerEpoch) &&
        isEngineStartupPhase(value.phase) &&
        isDatabaseAction(value.databaseAction) &&
        isPositiveInteger(value.timeoutMs)
      ) {
        return pass(value as CoordinatorToTabEnvelope);
      }
      break;
    case 'engine-replaced':
      if (
        hasOnlyKeys(value, [
          'coordinatorVersion',
          'kind',
          'ownerEpoch',
          'openOutcome',
          'queue',
        ]) &&
        isPositiveInteger(value.ownerEpoch) &&
        isEngineOpenOutcome(value.openOutcome) &&
        isCacheQueueState(value.queue)
      ) {
        return pass(value as CoordinatorToTabEnvelope);
      }
      break;
    case 'protocol-error':
      if (
        hasOnlyKeys(value, ['coordinatorVersion', 'kind', 'error']) &&
        isNonEmptyString(value.error)
      ) {
        return pass(value as CoordinatorToTabEnvelope);
      }
      break;
    case 'cache-unavailable':
      if (
        hasOnlyKeys(value, [
          'coordinatorVersion',
          'kind',
          'reason',
          'unavailableReason',
        ]) &&
        isNonEmptyString(value.reason) &&
        CACHE_UNAVAILABLE_REASONS.includes(
          value.unavailableReason as CacheUnavailableReason
        )
      ) {
        return pass(value as CoordinatorToTabEnvelope);
      }
      break;
    case 'pong':
      if (hasOnlyKeys(value, ['coordinatorVersion', 'kind'])) {
        return pass(value as CoordinatorToTabEnvelope);
      }
      break;
    case 'connection-closed':
    case 'cache-superseded':
      if (
        hasOnlyKeys(value, ['coordinatorVersion', 'kind', 'reason']) &&
        isNonEmptyString(value.reason)
      ) {
        return pass(value as CoordinatorToTabEnvelope);
      }
      break;
    case 'remove-stale-databases':
      if (
        hasOnlyKeys(value, [
          'coordinatorVersion',
          'kind',
          'tabId',
          'ownerEpoch',
        ]) &&
        isNonEmptyString(value.tabId) &&
        isPositiveInteger(value.ownerEpoch)
      ) {
        return pass(value as CoordinatorToTabEnvelope);
      }
      break;
  }
  return fail(`invalid ${value.kind} coordinator envelope`);
}

/** Validates the page's message starting a stale-database cleanup worker. */
export function validatePageToCleanupEnvelope(
  value: unknown
): EnvelopeValidation<PageToCleanupEnvelope> {
  if (
    isRecord(value) &&
    hasVersion(value) &&
    value.kind === 'remove-stale-databases' &&
    hasOnlyKeys(value, ['coordinatorVersion', 'kind', 'scope']) &&
    isNonEmptyString(value.scope)
  ) {
    return pass(value as PageToCleanupEnvelope);
  }
  return fail('invalid remove-stale-databases envelope');
}

/** Validates a cleanup worker's tally. */
export function validateCleanupToPageEnvelope(
  value: unknown
): EnvelopeValidation<CleanupToPageEnvelope> {
  if (
    isRecord(value) &&
    hasVersion(value) &&
    value.kind === 'stale-databases-removed' &&
    hasOnlyKeys(value, [
      'coordinatorVersion',
      'kind',
      'removed',
      'inUse',
      'keptWithQueuedMutations',
      'failed',
    ]) &&
    isSafeNonNegativeInteger(value.removed) &&
    isSafeNonNegativeInteger(value.inUse) &&
    isSafeNonNegativeInteger(value.keptWithQueuedMutations) &&
    typeof value.failed === 'boolean'
  ) {
    return pass(value as CleanupToPageEnvelope);
  }
  return fail('invalid stale-databases-removed envelope');
}

/** Validates the page's one-time DedicatedWorker activation message. */
export function validatePageToEngineEnvelope(
  value: unknown
): EnvelopeValidation<PageToEngineEnvelope> {
  if (
    isRecord(value) &&
    hasVersion(value) &&
    value.kind === 'activate-engine' &&
    hasOnlyKeys(value, [
      'coordinatorVersion',
      'kind',
      'scope',
      'tabId',
      'ownerEpoch',
      'databaseAction',
      'ownerLockName',
      'hotCapacity',
    ]) &&
    isNonEmptyString(value.scope) &&
    isNonEmptyString(value.tabId) &&
    isPositiveInteger(value.ownerEpoch) &&
    isDatabaseAction(value.databaseAction) &&
    isNonEmptyString(value.ownerLockName) &&
    isOptionalPositiveInteger(value.hotCapacity)
  ) {
    return pass(value as PageToEngineEnvelope);
  }
  return fail('invalid activate-engine envelope');
}

/** Validates an untrusted coordinator-to-engine direct-port message. */
export function validateCoordinatorToEngineEnvelope(
  value: unknown
): EnvelopeValidation<CoordinatorToEngineEnvelope> {
  if (!isRecord(value) || !hasVersion(value) || !isString(value.kind)) {
    return fail('invalid coordinator envelope header');
  }
  switch (value.kind) {
    case 'engine-request':
      if (
        hasOnlyKeys(value, [
          'coordinatorVersion',
          'kind',
          'ownerEpoch',
          'routeId',
          'request',
        ]) &&
        isPositiveInteger(value.ownerEpoch) &&
        isPositiveInteger(value.routeId) &&
        isCacheRequest(value.request) &&
        value.request.id === value.routeId
      ) {
        return pass(value as CoordinatorToEngineEnvelope);
      }
      break;
    case 'open-engine':
    case 'drain-engine':
      if (
        hasOnlyKeys(value, ['coordinatorVersion', 'kind', 'ownerEpoch']) &&
        isPositiveInteger(value.ownerEpoch)
      ) {
        return pass(value as CoordinatorToEngineEnvelope);
      }
      break;
    case 'heartbeat':
      if (
        hasOnlyKeys(value, [
          'coordinatorVersion',
          'kind',
          'ownerEpoch',
          'heartbeatId',
        ]) &&
        isPositiveInteger(value.ownerEpoch) &&
        isPositiveInteger(value.heartbeatId)
      ) {
        return pass(value as CoordinatorToEngineEnvelope);
      }
      break;
  }
  return fail(`invalid ${value.kind} coordinator envelope`);
}

/** Validates an untrusted engine-to-coordinator direct-port message. */
export function validateEngineToCoordinatorEnvelope(
  value: unknown
): EnvelopeValidation<EngineToCoordinatorEnvelope> {
  if (!isRecord(value) || !hasVersion(value) || !isString(value.kind)) {
    return fail('invalid coordinator envelope header');
  }
  switch (value.kind) {
    case 'engine-ready':
      if (
        hasOnlyKeys(value, [
          'coordinatorVersion',
          'kind',
          'tabId',
          'ownerEpoch',
          'ownerLockName',
          'ownerLockHeld',
          'ownerLockClientId',
          'databaseActionProof',
          'openOutcome',
          'queue',
        ]) &&
        isNonEmptyString(value.tabId) &&
        isPositiveInteger(value.ownerEpoch) &&
        isNonEmptyString(value.ownerLockName) &&
        value.ownerLockHeld === true &&
        (value.ownerLockClientId === undefined ||
          isNonEmptyString(value.ownerLockClientId)) &&
        isDatabaseActionProof(value.databaseActionProof) &&
        isEngineOpenOutcome(value.openOutcome) &&
        isCacheQueueState(value.queue)
      ) {
        return pass(value as EngineToCoordinatorEnvelope);
      }
      break;
    case 'engine-response':
      if (
        hasOnlyKeys(value, [
          'coordinatorVersion',
          'kind',
          'ownerEpoch',
          'routeId',
          'response',
        ]) &&
        isPositiveInteger(value.ownerEpoch) &&
        isPositiveInteger(value.routeId) &&
        isCacheResponse(value.response) &&
        (value.response.ok || value.response.errorCode === undefined) &&
        value.response.id === value.routeId
      ) {
        return pass(value as EngineToCoordinatorEnvelope);
      }
      break;
    case 'engine-push':
      if (
        hasOnlyKeys(value, [
          'coordinatorVersion',
          'kind',
          'ownerEpoch',
          'push',
        ]) &&
        isPositiveInteger(value.ownerEpoch) &&
        isCachePush(value.push)
      ) {
        return pass(value as EngineToCoordinatorEnvelope);
      }
      break;
    case 'engine-assets-ready':
    case 'owner-lock-acquired':
    case 'owner-lock-busy':
    case 'owner-lock-unavailable':
    case 'engine-drained':
      if (
        hasOnlyKeys(value, [
          'coordinatorVersion',
          'kind',
          'tabId',
          'ownerEpoch',
        ]) &&
        isNonEmptyString(value.tabId) &&
        isPositiveInteger(value.ownerEpoch)
      ) {
        return pass(value as EngineToCoordinatorEnvelope);
      }
      break;
    case 'engine-fatal':
      if (
        hasOnlyKeys(value, [
          'coordinatorVersion',
          'kind',
          'tabId',
          'ownerEpoch',
          'reason',
          'fatalCode',
        ]) &&
        isNonEmptyString(value.tabId) &&
        isPositiveInteger(value.ownerEpoch) &&
        isNonEmptyString(value.reason) &&
        isEngineFatalCode(value.fatalCode)
      ) {
        return pass(value as EngineToCoordinatorEnvelope);
      }
      break;
    case 'activation-failed':
      if (
        hasOnlyKeys(value, [
          'coordinatorVersion',
          'kind',
          'tabId',
          'ownerEpoch',
          'reason',
          'failureCode',
        ]) &&
        isNonEmptyString(value.tabId) &&
        isPositiveInteger(value.ownerEpoch) &&
        isNonEmptyString(value.reason) &&
        isActivationFailureCode(value.failureCode)
      ) {
        return pass(value as EngineToCoordinatorEnvelope);
      }
      break;
    case 'heartbeat-ack':
      if (
        hasOnlyKeys(value, [
          'coordinatorVersion',
          'kind',
          'ownerEpoch',
          'heartbeatId',
        ]) &&
        isPositiveInteger(value.ownerEpoch) &&
        isPositiveInteger(value.heartbeatId)
      ) {
        return pass(value as EngineToCoordinatorEnvelope);
      }
      break;
  }
  return fail(`invalid ${value.kind} coordinator envelope`);
}

const TAB_LIVENESS_LOCK_PREFIX = 'graphql-cache-tab:';

export const tabLivenessLockName = (scope: string, tabId: string): string =>
  `${TAB_LIVENESS_LOCK_PREFIX}${scope}:${tabId}`;

/**
 * Which coordinator a page connects to. The pages of one build share one, under
 * generation 0, unless its name stops answering: then they move to a new
 * generation, which is a new SharedWorker name.
 */
export type CoordinatorIdentity = {
  scope: string;
  buildTime: number;
  generation: number;
};

const coordinatorBuildName = ({
  scope,
  buildTime,
}: Pick<CoordinatorIdentity, 'scope' | 'buildTime'>): string =>
  `graphql-cache-coordinator:${scope}:${buildTime}`;

export const coordinatorWorkerName = (identity: CoordinatorIdentity): string =>
  identity.generation === 0
    ? coordinatorBuildName(identity)
    : `${coordinatorBuildName(identity)}:${identity.generation}`;

/** Each coordinator has its own, so one that is gone never shares a name with
 * the one that replaced it. */
export const coordinatorLivenessLockName = (
  identity: CoordinatorIdentity,
  coordinatorId: string
): string =>
  `${coordinatorBuildName(identity)}:${identity.generation}:${coordinatorId}`;

/** The generation of the coordinator that `lockName` is the liveness lock of,
 * if it is one of this scope and build. */
export function generationFromCoordinatorLockName(
  build: Pick<CoordinatorIdentity, 'scope' | 'buildTime'>,
  lockName: string
): number | undefined {
  const prefix = `${coordinatorBuildName(build)}:`;
  if (!lockName.startsWith(prefix)) return;
  const generation = /^(\d+):./.exec(lockName.slice(prefix.length))?.[1];
  return generation === undefined ? undefined : Number(generation);
}

/** Held by the page that is starting a new generation, so that the others wait
 * for it and join. */
export const newCoordinatorLockName = (
  build: Pick<CoordinatorIdentity, 'scope' | 'buildTime'>
): string => `${coordinatorBuildName(build)}:new`;

/** The tab id in a liveness lock name for `scope`, if it is one. */
export function tabIdFromLivenessLockName(
  scope: string,
  lockName: string
): string | undefined {
  const prefix = `${TAB_LIVENESS_LOCK_PREFIX}${scope}:`;
  if (!lockName.startsWith(prefix)) return;
  const tabId = lockName.slice(prefix.length);
  return tabId.length > 0 ? tabId : undefined;
}

/**
 * Storage versions embedded in the physical database name. Mirrors
 * `CACHE_SCHEMA_COMPATIBILITY_EPOCH`, `CACHE_FORMAT_VERSION` and
 * `STORAGE_SCHEMA_VERSION` in the Rust crates: a parity test compares them,
 * and the engine checks its WASM before touching storage.
 */
export const CACHE_STORAGE_VERSION = {
  schemaCompatibilityEpoch: 4,
  formatVersion: 4,
  storageSchemaVersion: 14,
} as const;

/**
 * Storage versions in use when database names began to embed versions; a
 * build at exactly these keeps the unversioned name. Mirrors
 * `UNVERSIONED_STORAGE_VERSIONS` in cache-core.
 */
export const UNVERSIONED_STORAGE_VERSION = {
  schemaCompatibilityEpoch: 3,
  formatVersion: 3,
  storageSchemaVersion: 11,
} as const;

const DATABASE_PREFIX = 'graphql-cache:';

type StorageVersionTuple = readonly [number, number, number];

const versionTuple = (
  version: typeof CACHE_STORAGE_VERSION | typeof UNVERSIONED_STORAGE_VERSION
): StorageVersionTuple => [
  version.schemaCompatibilityEpoch,
  version.formatVersion,
  version.storageSchemaVersion,
];

/** Compared as a tuple, like the WASM: the first version that differs decides. */
const compareVersions = (
  left: StorageVersionTuple,
  right: StorageVersionTuple
): number => {
  const index = left.findIndex((version, at) => version !== right[at]);
  return index < 0 ? 0 : (left[index] ?? 0) - (right[index] ?? 0);
};

/** Mirrors `cache_database_name`: the physical database this build opens. */
export function cacheDatabaseIdentity(scope: string): string {
  const unversioned = `${DATABASE_PREFIX}${scope}`;
  const own = versionTuple(CACHE_STORAGE_VERSION);
  if (compareVersions(own, versionTuple(UNVERSIONED_STORAGE_VERSION)) === 0) {
    return unversioned;
  }
  return `${unversioned}:s${own[0]}.v${own[1]}.t${own[2]}`;
}

/**
 * Whether `identity` is one of this scope's databases that this build does
 * not open and that no newer build could want: the unversioned name once this
 * build's versions have moved past it, or another name for versions no newer
 * than this build's. A newer version belongs to a build that may come back,
 * for example after a rollback. Mirrors the WASM's own check.
 */
export function isStaleCacheDatabaseIdentity(
  scope: string,
  identity: string
): boolean {
  const unversioned = `${DATABASE_PREFIX}${scope}`;
  const version =
    identity === unversioned
      ? versionTuple(UNVERSIONED_STORAGE_VERSION)
      : storageVersion(unversioned, identity);
  return (
    identity !== cacheDatabaseIdentity(scope) &&
    version !== undefined &&
    compareVersions(version, versionTuple(CACHE_STORAGE_VERSION)) <= 0
  );
}

/** The `[epoch, format, storage]` versions embedded in a database name. */
function storageVersion(
  unversioned: string,
  identity: string
): StorageVersionTuple | undefined {
  if (!identity.startsWith(unversioned)) return;
  const match = /^:s(\d+)\.v(\d+)\.t(\d+)$/.exec(
    identity.slice(unversioned.length)
  );
  if (!match) return;
  const [epoch, format, storage] = match.slice(1).map(Number);
  if (
    !Number.isSafeInteger(epoch) ||
    !Number.isSafeInteger(format) ||
    !Number.isSafeInteger(storage)
  ) {
    return;
  }
  return [epoch ?? 0, format ?? 0, storage ?? 0];
}

/** Mirrors turso-opfs's canonical lock derivation without exposing a new lock. */
export function databaseOwnerLockName(scope: string): string {
  const databaseIdentity = cacheDatabaseIdentity(scope);
  const byteLength = new TextEncoder().encode(databaseIdentity).byteLength;
  return `macro:turso-opfs:v1:${byteLength}:${databaseIdentity}`;
}
