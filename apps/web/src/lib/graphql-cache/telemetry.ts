import { match } from 'ts-pattern';
import type { CacheRequest } from './protocol';

/** Fixed cache telemetry names. Dashboards must not accept ad-hoc names. */
export const CACHE_TELEMETRY_EVENT_NAMES = [
  'graphql_cache.wasm_download',
  'graphql_cache.wasm_compile',
  // The page's download and compile ahead of its engine worker, which may
  // never start: a follower tab's compile is dropped unused.
  'graphql_cache.wasm_prefetch_download',
  'graphql_cache.wasm_prefetch_compile',
  'graphql_cache.wasm_instantiate',
  'graphql_cache.schema_init',
  'graphql_cache.queue_read',
  'graphql_cache.recovery_wipe',
  'graphql_cache.queue_import',
  'graphql_cache.db_ready',
  'graphql_cache.host_ready',
  'graphql_cache.registration_retry',
  'graphql_cache.host_request',
  'graphql_cache.coordinator_request',
  'graphql_cache.engine_request',
  'graphql_cache.transaction',
  'graphql_cache.read',
  'graphql_cache.slow_query',
  'graphql_cache.slow_request',
  'graphql_cache.owner',
  'graphql_cache.stale_drop',
  'graphql_cache.lock_wait',
  'graphql_cache.storage_reset_required',
  'graphql_cache.logical_reset',
  'graphql_cache.revision_advance',
  'graphql_cache.change_batch',
  'graphql_cache.reset_wipe',
  'graphql_cache.origin_storage_pressure',
  'graphql_cache.linear_memory',
  'graphql_cache.queue_diagnostics',
  'graphql_cache.wal_checkpoint',
  'graphql_cache.attachment_facts',
  // A failed flush of the WAL that cache COMMITs appended to.
  'graphql_cache.wal_flush',
  // The engine's COMMITs and storage writes and flushes since its last report.
  'graphql_cache.storage_io',
  'graphql_cache.navigation',
  'graphql_cache.aggregate',
] as const;

export type CacheTelemetryEventName =
  (typeof CACHE_TELEMETRY_EVENT_NAMES)[number];

export const CACHE_OPERATION_CATEGORIES = [
  'initialization',
  'read',
  'write',
  'transaction',
  'queue',
  'inspection',
  'invalidation',
  'lifecycle',
  'storage',
  'navigation',
  // A streamed sync run and its stop: a request that lasts as long as its
  // stream, kept out of the write and lifecycle numbers.
  'sync',
  'unknown',
] as const;
export type CacheOperationCategory =
  (typeof CACHE_OPERATION_CATEGORIES)[number];

export const CACHE_TELEMETRY_OUTCOMES = [
  'success',
  'error',
  'hit',
  'miss',
  'graceful',
  'abrupt',
  'granted',
  'denied',
  'unknown',
] as const;
export type CacheTelemetryOutcome = (typeof CACHE_TELEMETRY_OUTCOMES)[number];

export const CACHE_OPEN_OUTCOMES = [
  'opened-existing',
  'opened-new',
  'reset-incompatible',
  'reset-corrupt',
  'reset-storage-uncertain',
] as const;
export type CacheOpenOutcome = (typeof CACHE_OPEN_OUTCOMES)[number];

/** What opening a cache with this build's GraphQL schema did to its records:
 * nothing, a compatible change, dropping the changed types, or a reset. */
export const CACHE_SCHEMA_CHANGES = [
  'unchanged',
  'compatible',
  'types',
  'reset',
] as const;
export type CacheSchemaChange = (typeof CACHE_SCHEMA_CHANGES)[number];

/** Why a schema change dropped every record. */
export const CACHE_SCHEMA_RESET_REASONS = [
  'unreadable',
  'roots',
  'invalid',
  'failed',
] as const;
export type CacheSchemaResetReason =
  (typeof CACHE_SCHEMA_RESET_REASONS)[number];

/** What became of the mutations a wiped database queued: `none` without any,
 * `kept` with every one queued under its own ID, `partial` with some lost or
 * queued under new IDs, and none of them otherwise. */
export const CACHE_QUEUE_OUTCOMES = [
  'none',
  'kept',
  'partial',
  'unreadable',
  'abandoned',
] as const;
export type CacheQueueOutcome = (typeof CACHE_QUEUE_OUTCOMES)[number];

export const CACHE_QUEUE_DIAGNOSTICS_AVAILABILITY = [
  'available',
  'unavailable',
] as const;
export type CacheQueueDiagnosticsAvailability =
  (typeof CACHE_QUEUE_DIAGNOSTICS_AVAILABILITY)[number];

export const CACHE_REVISION_CATEGORIES = [
  'authoritative-write',
  'optimistic-enqueue',
  'optimistic-commit',
  'optimistic-rollback',
  'external-invalidation',
  'deletion',
  'clear',
] as const;
export type CacheRevisionCategory = (typeof CACHE_REVISION_CATEGORIES)[number];

/** Payload-free, bounded error classes shared by all cache layers. */
export const CACHE_ERROR_CODES = [
  'none',
  'unsupported',
  'timeout',
  'wasm-download',
  'wasm-compile',
  'wasm-instantiate',
  'schema',
  'integrity',
  'opfs-unavailable',
  'opfs-quota',
  'opfs-io',
  'lock',
  'superseded',
  'owner-lost',
  'protocol',
  'transport',
  'storage-reset',
  'initialization',
  'unknown',
] as const;
export type CacheErrorCode = (typeof CACHE_ERROR_CODES)[number];

export const CACHE_RESET_REASONS = [
  'explicit-clear',
  'identity-change',
  'namespace-mismatch',
  'integrity-failure',
  'storage-reset-required',
  'abrupt-owner-loss',
  'storage-eviction',
  'quota-failure',
  'unknown',
] as const;
export type CacheResetReason = (typeof CACHE_RESET_REASONS)[number];

export const CACHE_OWNER_EVENTS = [
  'elected',
  'activated',
  'graceful-drain-started',
  'drain-timed-out',
  'graceful-drain-completed',
  'visibility-handoff-started',
  'visibility-handoff-blocked',
  'visibility-handoff-completed',
  'park-started',
  'parked',
  'unpark-started',
  'unpark-completed',
  'navigation-departure',
  'coordinator-restarted',
  'startup-unanswered',
  'coordinator-renamed',
  'coordinator-replaced',
  'abrupt-loss',
  'replacement',
  'multiple-owner-detected',
  'owner-lock-unavailable',
  'storage-busy',
  'takeover-granted',
  'superseded',
  // A newer build waits for the queue heads this build's pages claimed.
  'settlement-wait-started',
  'settlement-wait-ended',
  // A hidden owner drains, after its time hidden: for a visible tab, or at the
  // idle limit while none is.
  'hidden-drain-for-visible-tab',
  'hidden-drain-idle-limit',
  'stale-databases-removed',
  'stale-database-kept',
] as const;
export type CacheOwnerEvent = (typeof CACHE_OWNER_EVENTS)[number];

/**
 * What showed a page its coordinator restarted: a second ready frame on its
 * port, the coordinator's liveness lock freed, the coordinator's own notice
 * that it closed, or a ping nobody answered.
 */
export const CACHE_RESTART_REASONS = [
  'ready-again',
  'ended',
  'closed',
  'unanswered',
] as const;
export type CacheRestartReason = (typeof CACHE_RESTART_REASONS)[number];

/**
 * Why a cache failed closed, leaving its tabs on the network: the engine gave
 * up waiting for the owner lock, another build holds the database and could
 * not be asked to yield (no BroadcastChannel) or declined, the database files
 * stayed open elsewhere, or a newer build took the database over.
 */
export const CACHE_UNAVAILABLE_REASONS = [
  'owner-lock-timeout',
  'no-takeover-channel',
  'holder-kept',
  'files-busy',
  'recovery-failed',
  'superseded',
] as const;
export type CacheUnavailableReason = (typeof CACHE_UNAVAILABLE_REASONS)[number];

export const CACHE_ROLLOUT_COHORTS = [
  'control',
  'treatment',
  'override',
  'unknown',
] as const;
export type CacheRolloutCohort = (typeof CACHE_ROLLOUT_COHORTS)[number];

/**
 * Error types a cache failure is recorded with. Engine, browser and storage
 * errors name their type; anything else is `other`. Types never carry data.
 */
export const CACHE_ERROR_NAMES = [
  'Error',
  'RuntimeError',
  'CompileError',
  'LinkError',
  'RangeError',
  'TypeError',
  'ReferenceError',
  'SyntaxError',
  'AbortError',
  'TimeoutError',
  'QuotaExceededError',
  'NotFoundError',
  'NotAllowedError',
  'NotReadableError',
  'NoModificationAllowedError',
  'InvalidStateError',
  'InvalidModificationError',
  'SecurityError',
  'DataError',
  'OperationError',
  'UnknownError',
  'other',
] as const;
export type CacheErrorName = (typeof CACHE_ERROR_NAMES)[number];

/**
 * Known engine and browser failures, recognized from fixed phrases in the
 * message so the message itself is never exported.
 */
export const CACHE_ERROR_DETAILS = [
  'out-of-memory',
  'unreachable',
  'memory-out-of-bounds',
  'stack-overflow',
  'indirect-call',
  'worker-terminated',
  'fetch-failed',
  'disk-full',
  'other',
] as const;
export type CacheErrorDetail = (typeof CACHE_ERROR_DETAILS)[number];

/** Every engine request kind, so a new kind fails to compile until listed. */
const CACHE_REQUEST_KINDS: Readonly<Record<CacheRequest['kind'], true>> = {
  init: true,
  read: true,
  'current-revision': true,
  'read-records-by-keys': true,
  search: true,
  'people-search': true,
  'people-references': true,
  'people-sql': true,
  'contact-snapshot': true,
  'people-context': true,
  'entity-filter': true,
  'calendar-range': true,
  write: true,
  hydrate: true,
  'calendar-commit': true,
  'people-update': true,
  'contact-reconcile': true,
  'enqueue-optimistic-mutation': true,
  'claim-next-mutation': true,
  'defer-optimistic-write': true,
  'commit-optimistic-write': true,
  'rollback-optimistic-write': true,
  'inspect-query': true,
  'inspect-query-variants': true,
  invalidate: true,
  'delete-records': true,
  teardown: true,
  clear: true,
  'current-storage-generation': true,
  'current-authority': true,
  'transition-authority': true,
  'inspect-mutations': true,
  'sync-start': true,
  'sync-stop': true,
  'sync-fence': true,
  'sync-lanes': true,
};

/** Which WAL copy a `graphql_cache.wal_checkpoint` was: one run while the
 * engine was quiet, or one run right after the COMMIT that took the WAL to its
 * cap, while that request waited. */
export const CACHE_CHECKPOINT_KINDS = ['idle', 'capped'] as const;
export type CacheCheckpointKind = (typeof CACHE_CHECKPOINT_KINDS)[number];

export type CacheTelemetryObservation = {
  name: CacheTelemetryEventName;
  /** Original fixed event name represented by an aggregate envelope. */
  aggregatedEventName?: CacheTelemetryEventName;
  operationCategory: CacheOperationCategory;
  outcome?: CacheTelemetryOutcome;
  errorCode?: CacheErrorCode;
  errorName?: CacheErrorName;
  errorDetail?: CacheErrorDetail;
  resetReason?: CacheResetReason;
  ownerEvent?: CacheOwnerEvent;
  unavailableReason?: CacheUnavailableReason;
  persistence?: 'granted' | 'denied' | 'unknown';
  openOutcome?: CacheOpenOutcome;
  /** The open's schema change (`graphql_cache.schema_init`). */
  schemaChange?: CacheSchemaChange;
  schemaResetReason?: CacheSchemaResetReason;
  schemaChangedTypes?: number;
  schemaDroppedRecords?: number;
  schemaIncompleteDocuments?: number;
  schemaRetiredOverlays?: number;
  /** How long the open spent bringing its records to the schema. */
  schemaAdoptMs?: number;
  queueOutcome?: CacheQueueOutcome;
  queueKept?: number;
  queueDropped?: number;
  queueDiagnosticsAvailability?: CacheQueueDiagnosticsAvailability;
  revisionCategory?: CacheRevisionCategory;
  resetAttempt?: 'wipe-before-open';
  durationMs?: number;
  /** FNV-1a of the unexpanded SQL template text; never of bound values. */
  queryFingerprint?: string;
  /**
   * The slow statement's template text, sent by the engine the first time a
   * worker reports its fingerprint: SQL written in the engine's source, with
   * `?` placeholders for every value. The engine never sends a statement that
   * embeds other text, nor any bound value.
   */
  queryTemplate?: string;
  bytes?: number;
  highWaterBytes?: number;
  usageBytes?: number;
  quotaBytes?: number;
  ratio?: number;
  count?: number;
  sampleRate?: number;
  queueDepth?: number;
  oldestAgeMs?: number;
  /** Frames in the WAL when a checkpoint ran (`graphql_cache.wal_checkpoint`). */
  walFrames?: number;
  checkpointKind?: CacheCheckpointKind;
  /** Storage write requests during a slow query or a checkpoint, or since the
   * last `graphql_cache.storage_io`. A COMMIT's writes append to the WAL. */
  storageWrites?: number;
  storageWriteBytes?: number;
  storageWriteMs?: number;
  /** Flushes of storage to disk, and the time they took, over the same span. */
  storageFlushes?: number;
  storageFlushMs?: number;
  /** COMMITs that wrote since the last `graphql_cache.storage_io`, and their
   * time, WAL append and flush included. */
  commits?: number;
  commitMs?: number;
  /** The engine request a `slow_request` timed; a fixed protocol name. */
  requestKind?: CacheRequest['kind'];
  /** How long a `slow_request` waited in the engine queue before it ran. */
  queueWaitMs?: number;
  /** How long a reported write spent proving which live views it left unchanged. */
  proofMs?: number;
  /** A write whose view proof failed, reported even when the write was fast. */
  proofFailed?: boolean;
  /** For a write run in slices: its prepare, the slices before its commit
   * (projection passes and the stage), the longest of them, its commit, and
   * the time spent answering reads between them. */
  prepareMs?: number;
  slices?: number;
  longestSliceMs?: number;
  writeCommitMs?: number;
  readsBetweenMs?: number;
  /** Why a `coordinator-restarted` page reconnects. The page records this
   * and the four fields below itself, so the worker relay never carries them. */
  restartReason?: CacheRestartReason;
  /** Restarts since a connection last lasted `COORDINATOR_HEALTHY_MS`. */
  restartCount?: number;
  /** How long a page waits, after a restart, before it reconnects. */
  backoffMs?: number;
  /** How long the connection a restart ended had lasted since its handshake. */
  uptimeMs?: number;
  pageHidden?: boolean;
};

/** The only cohort/browser/backend dimensions permitted on exported events. */
export type CacheTelemetryContext = {
  browserFamily: 'chromium' | 'firefox' | 'safari' | 'other';
  browserVersion: string;
  appVersion: string;
  backend: 'turso-wasm-opfs';
  rolloutCohort: CacheRolloutCohort;
};

export type CacheTelemetryEnvelope = Readonly<
  CacheTelemetryContext & CacheTelemetryObservation
>;

export interface CacheTelemetryObservationSink {
  emit(observation: CacheTelemetryObservation): void;
}

export interface CacheTelemetrySink {
  emit(event: CacheTelemetryEnvelope): void;
}

export interface CacheTelemetryRecorderLike {
  record(observation: CacheTelemetryObservation): void;
  flush(): void;
}

/** Longest slow-query template accepted, in UTF-8 bytes, as the engine caps it. */
export const SLOW_QUERY_TEMPLATE_BYTES = 8 * 1024;

const UTF8_ENCODER = new TextEncoder();
const FNV_OFFSET_BASIS = 0xcbf29ce484222325n;
const FNV_PRIME = 0x100000001b3n;

/** The engine's statement fingerprint: FNV-1a 64 of the template's UTF-8. */
function fnv1a64Hex(bytes: Uint8Array): string {
  let hash = FNV_OFFSET_BASIS;
  for (const byte of bytes) {
    hash = BigInt.asUintN(64, (hash ^ BigInt(byte)) * FNV_PRIME);
  }
  return hash.toString(16).padStart(16, '0');
}

// Every place a marker starts, overlapping ones included; the engine writes the
// length in canonical decimal.
const EXCERPT_MARKERS = /(?= \/\* ([1-9]\d*) bytes \*\/ )/g;

/**
 * Whether `bytes` has the engine's excerpt form for a template longer than the
 * bound (`bounded` in `cache_turso/src/query_telemetry.rs`): its first and last
 * halves around ` /* <length> bytes *\/ `, each half cut to a character
 * boundary at most three bytes short. An excerpt cannot be hashed back to its
 * fingerprint, so its form is what is checked.
 */
function isEngineExcerpt(value: string, bytes: Uint8Array): boolean {
  // The template can hold marker-like comments of its own: try each one.
  for (const marker of value.matchAll(EXCERPT_MARKERS)) {
    const length = Number(marker[1]);
    if (!Number.isSafeInteger(length) || length <= SLOW_QUERY_TEMPLATE_BYTES)
      continue;
    const markerBytes = ` /* ${marker[1]} bytes */ `.length;
    const half = Math.floor((SLOW_QUERY_TEMPLATE_BYTES - markerBytes) / 2);
    const head = UTF8_ENCODER.encode(value.slice(0, marker.index)).length;
    const tail = bytes.length - head - markerBytes;
    if (head <= half && head >= half - 3 && tail <= half && tail >= half - 3)
      return true;
  }
  return false;
}

/**
 * The template, only when it is the text its fingerprint was taken from, or
 * the engine's excerpt of a longer one. The engine fingerprints the unexpanded
 * template, so expanded SQL or other text posted beside a real fingerprint
 * does not match and is dropped.
 */
function slowQueryTemplate(
  value: unknown,
  fingerprint: string
): string | undefined {
  // A code unit is at least one byte, so a longer string is never encoded.
  if (
    typeof value !== 'string' ||
    value.length === 0 ||
    value.length > SLOW_QUERY_TEMPLATE_BYTES
  )
    return undefined;
  const bytes = UTF8_ENCODER.encode(value);
  if (bytes.length > SLOW_QUERY_TEMPLATE_BYTES) return undefined;
  return fnv1a64Hex(bytes) === fingerprint || isEngineExcerpt(value, bytes)
    ? value
    : undefined;
}

/** A slow query's fingerprint, and its template only beside a valid one. */
function slowQueryFields(
  input: CacheTelemetryObservation
): Pick<CacheTelemetryObservation, 'queryFingerprint' | 'queryTemplate'> {
  if (
    input.name !== 'graphql_cache.slow_query' ||
    typeof input.queryFingerprint !== 'string' ||
    !/^[0-9a-f]{16}$/.test(input.queryFingerprint)
  )
    return {};
  const queryTemplate = slowQueryTemplate(
    input.queryTemplate,
    input.queryFingerprint
  );
  return queryTemplate === undefined
    ? { queryFingerprint: input.queryFingerprint }
    : { queryFingerprint: input.queryFingerprint, queryTemplate };
}

const HIGH_VOLUME_NAMES = new Set<CacheTelemetryEventName>([
  'graphql_cache.host_request',
  'graphql_cache.coordinator_request',
  'graphql_cache.engine_request',
  'graphql_cache.transaction',
  'graphql_cache.read',
]);

const boundedNumber = (
  value: number | undefined,
  maximum = Number.MAX_SAFE_INTEGER
): number | undefined =>
  value !== undefined && Number.isFinite(value) && value >= 0
    ? Math.min(value, maximum)
    : undefined;

function sanitizeObservation(
  input: CacheTelemetryObservation
): CacheTelemetryObservation | undefined {
  if (!CACHE_TELEMETRY_EVENT_NAMES.includes(input.name)) return;
  if (!CACHE_OPERATION_CATEGORIES.includes(input.operationCategory)) return;

  return {
    name: input.name,
    ...(input.name === 'graphql_cache.aggregate' &&
    input.aggregatedEventName !== undefined &&
    HIGH_VOLUME_NAMES.has(input.aggregatedEventName)
      ? { aggregatedEventName: input.aggregatedEventName }
      : {}),
    operationCategory: input.operationCategory,
    ...(input.outcome !== undefined &&
    CACHE_TELEMETRY_OUTCOMES.includes(input.outcome)
      ? { outcome: input.outcome }
      : {}),
    ...(input.errorCode !== undefined &&
    CACHE_ERROR_CODES.includes(input.errorCode)
      ? { errorCode: input.errorCode }
      : {}),
    ...(input.errorName !== undefined &&
    CACHE_ERROR_NAMES.includes(input.errorName)
      ? { errorName: input.errorName }
      : {}),
    ...(input.errorDetail !== undefined &&
    CACHE_ERROR_DETAILS.includes(input.errorDetail)
      ? { errorDetail: input.errorDetail }
      : {}),
    ...(input.resetReason !== undefined &&
    CACHE_RESET_REASONS.includes(input.resetReason)
      ? { resetReason: input.resetReason }
      : {}),
    ...(input.ownerEvent !== undefined &&
    CACHE_OWNER_EVENTS.includes(input.ownerEvent)
      ? { ownerEvent: input.ownerEvent }
      : {}),
    ...(input.unavailableReason !== undefined &&
    CACHE_UNAVAILABLE_REASONS.includes(input.unavailableReason)
      ? { unavailableReason: input.unavailableReason }
      : {}),
    ...(input.persistence === 'granted' ||
    input.persistence === 'denied' ||
    input.persistence === 'unknown'
      ? { persistence: input.persistence }
      : {}),
    ...(input.openOutcome !== undefined &&
    CACHE_OPEN_OUTCOMES.includes(input.openOutcome)
      ? { openOutcome: input.openOutcome }
      : {}),
    ...(input.schemaChange !== undefined &&
    CACHE_SCHEMA_CHANGES.includes(input.schemaChange)
      ? { schemaChange: input.schemaChange }
      : {}),
    ...(input.schemaResetReason !== undefined &&
    CACHE_SCHEMA_RESET_REASONS.includes(input.schemaResetReason)
      ? { schemaResetReason: input.schemaResetReason }
      : {}),
    ...(boundedNumber(input.schemaChangedTypes) !== undefined
      ? { schemaChangedTypes: boundedNumber(input.schemaChangedTypes) }
      : {}),
    ...(boundedNumber(input.schemaDroppedRecords) !== undefined
      ? { schemaDroppedRecords: boundedNumber(input.schemaDroppedRecords) }
      : {}),
    ...(boundedNumber(input.schemaIncompleteDocuments) !== undefined
      ? {
          schemaIncompleteDocuments: boundedNumber(
            input.schemaIncompleteDocuments
          ),
        }
      : {}),
    ...(boundedNumber(input.schemaRetiredOverlays) !== undefined
      ? { schemaRetiredOverlays: boundedNumber(input.schemaRetiredOverlays) }
      : {}),
    ...(boundedNumber(input.schemaAdoptMs, 3_600_000) !== undefined
      ? { schemaAdoptMs: boundedNumber(input.schemaAdoptMs, 3_600_000) }
      : {}),
    ...(input.queueOutcome !== undefined &&
    CACHE_QUEUE_OUTCOMES.includes(input.queueOutcome)
      ? { queueOutcome: input.queueOutcome }
      : {}),
    ...(boundedNumber(input.queueKept) !== undefined
      ? { queueKept: boundedNumber(input.queueKept) }
      : {}),
    ...(boundedNumber(input.queueDropped) !== undefined
      ? { queueDropped: boundedNumber(input.queueDropped) }
      : {}),
    ...(input.queueDiagnosticsAvailability !== undefined &&
    CACHE_QUEUE_DIAGNOSTICS_AVAILABILITY.includes(
      input.queueDiagnosticsAvailability
    )
      ? {
          queueDiagnosticsAvailability: input.queueDiagnosticsAvailability,
        }
      : {}),
    ...(input.revisionCategory !== undefined &&
    CACHE_REVISION_CATEGORIES.includes(input.revisionCategory)
      ? { revisionCategory: input.revisionCategory }
      : {}),
    ...(input.resetAttempt === 'wipe-before-open'
      ? { resetAttempt: input.resetAttempt }
      : {}),
    ...(boundedNumber(input.durationMs, 3_600_000) !== undefined
      ? { durationMs: boundedNumber(input.durationMs, 3_600_000) }
      : {}),
    ...slowQueryFields(input),
    ...(boundedNumber(input.bytes) !== undefined
      ? { bytes: boundedNumber(input.bytes) }
      : {}),
    ...(boundedNumber(input.highWaterBytes) !== undefined
      ? { highWaterBytes: boundedNumber(input.highWaterBytes) }
      : {}),
    ...(boundedNumber(input.usageBytes) !== undefined
      ? { usageBytes: boundedNumber(input.usageBytes) }
      : {}),
    ...(boundedNumber(input.quotaBytes) !== undefined
      ? { quotaBytes: boundedNumber(input.quotaBytes) }
      : {}),
    ...(boundedNumber(input.ratio, 1) !== undefined
      ? { ratio: boundedNumber(input.ratio, 1) }
      : {}),
    ...(boundedNumber(input.count) !== undefined
      ? { count: boundedNumber(input.count) }
      : {}),
    ...(boundedNumber(input.sampleRate) !== undefined
      ? { sampleRate: boundedNumber(input.sampleRate) }
      : {}),
    ...(boundedNumber(input.queueDepth) !== undefined
      ? { queueDepth: boundedNumber(input.queueDepth) }
      : {}),
    ...(boundedNumber(input.oldestAgeMs, 31_536_000_000) !== undefined
      ? { oldestAgeMs: boundedNumber(input.oldestAgeMs, 31_536_000_000) }
      : {}),
    ...(boundedNumber(input.walFrames) !== undefined
      ? { walFrames: boundedNumber(input.walFrames) }
      : {}),
    ...(input.checkpointKind !== undefined &&
    CACHE_CHECKPOINT_KINDS.includes(input.checkpointKind)
      ? { checkpointKind: input.checkpointKind }
      : {}),
    ...(boundedNumber(input.storageWrites) !== undefined
      ? { storageWrites: boundedNumber(input.storageWrites) }
      : {}),
    ...(boundedNumber(input.storageWriteBytes) !== undefined
      ? { storageWriteBytes: boundedNumber(input.storageWriteBytes) }
      : {}),
    ...(boundedNumber(input.storageWriteMs, 3_600_000) !== undefined
      ? { storageWriteMs: boundedNumber(input.storageWriteMs, 3_600_000) }
      : {}),
    ...(boundedNumber(input.storageFlushes) !== undefined
      ? { storageFlushes: boundedNumber(input.storageFlushes) }
      : {}),
    ...(boundedNumber(input.storageFlushMs, 3_600_000) !== undefined
      ? { storageFlushMs: boundedNumber(input.storageFlushMs, 3_600_000) }
      : {}),
    ...(boundedNumber(input.commits) !== undefined
      ? { commits: boundedNumber(input.commits) }
      : {}),
    ...(boundedNumber(input.commitMs, 3_600_000) !== undefined
      ? { commitMs: boundedNumber(input.commitMs, 3_600_000) }
      : {}),
    ...(typeof input.requestKind === 'string' &&
    Object.hasOwn(CACHE_REQUEST_KINDS, input.requestKind)
      ? { requestKind: input.requestKind }
      : {}),
    ...(boundedNumber(input.queueWaitMs, 3_600_000) !== undefined
      ? { queueWaitMs: boundedNumber(input.queueWaitMs, 3_600_000) }
      : {}),
    ...(boundedNumber(input.proofMs, 3_600_000) !== undefined
      ? { proofMs: boundedNumber(input.proofMs, 3_600_000) }
      : {}),
    ...(input.proofFailed === true ? { proofFailed: true } : {}),
    ...(boundedNumber(input.prepareMs, 3_600_000) !== undefined
      ? { prepareMs: boundedNumber(input.prepareMs, 3_600_000) }
      : {}),
    ...(boundedNumber(input.slices) !== undefined
      ? { slices: boundedNumber(input.slices) }
      : {}),
    ...(boundedNumber(input.longestSliceMs, 3_600_000) !== undefined
      ? { longestSliceMs: boundedNumber(input.longestSliceMs, 3_600_000) }
      : {}),
    ...(boundedNumber(input.writeCommitMs, 3_600_000) !== undefined
      ? { writeCommitMs: boundedNumber(input.writeCommitMs, 3_600_000) }
      : {}),
    ...(boundedNumber(input.readsBetweenMs, 3_600_000) !== undefined
      ? { readsBetweenMs: boundedNumber(input.readsBetweenMs, 3_600_000) }
      : {}),
    ...(input.restartReason !== undefined &&
    CACHE_RESTART_REASONS.includes(input.restartReason)
      ? { restartReason: input.restartReason }
      : {}),
    ...(boundedNumber(input.restartCount, 1_000_000) !== undefined
      ? { restartCount: boundedNumber(input.restartCount, 1_000_000) }
      : {}),
    ...(boundedNumber(input.backoffMs, 3_600_000) !== undefined
      ? { backoffMs: boundedNumber(input.backoffMs, 3_600_000) }
      : {}),
    ...(boundedNumber(input.uptimeMs, 31_536_000_000) !== undefined
      ? { uptimeMs: boundedNumber(input.uptimeMs, 31_536_000_000) }
      : {}),
    ...(typeof input.pageHidden === 'boolean'
      ? { pageHidden: input.pageHidden }
      : {}),
  };
}

type Aggregate = {
  template: CacheTelemetryObservation;
  count: number;
  totalDurationMs: number;
};

/**
 * Exception-isolated recorder. High-volume successes are counted in bounded
 * aggregates and sampled; every error remains individually visible.
 */
export class CacheTelemetryRecorder implements CacheTelemetryRecorderLike {
  private readonly sampleSequences = new Map<string, number>();
  private readonly aggregates = new Map<string, Aggregate>();

  constructor(
    private readonly sink: CacheTelemetryObservationSink,
    private readonly sampleRate = 100,
    private readonly aggregateEvery = 50
  ) {}

  record(input: CacheTelemetryObservation): void {
    try {
      const observation = sanitizeObservation(input);
      if (!observation) return;
      if (!HIGH_VOLUME_NAMES.has(observation.name)) {
        this.safeEmit(observation);
        return;
      }
      const isError =
        observation.outcome === 'error' ||
        observation.errorCode === 'owner-lost';
      if (isError) {
        // Make the denominator current before the raw error is observable.
        // Matching successes remain counted exactly once in aggregates.
        this.flushMatchingSuccesses(observation);
        this.safeEmit({ ...observation, sampleRate: 1 });
        return;
      }

      const key = JSON.stringify([
        observation.name,
        observation.operationCategory,
        observation.outcome ?? 'unknown',
        observation.errorCode ?? 'none',
      ]);
      const aggregate = this.aggregates.get(key) ?? {
        template: observation,
        count: 0,
        totalDurationMs: 0,
      };
      const weight = observation.count ?? 1;
      aggregate.count += weight;
      aggregate.totalDurationMs += (observation.durationMs ?? 0) * weight;
      this.aggregates.set(key, aggregate);
      if (aggregate.count >= this.aggregateEvery) this.flushOne(key, aggregate);

      const sampleSequence = (this.sampleSequences.get(key) ?? 0) + 1;
      this.sampleSequences.set(key, sampleSequence);
      const mustEmit =
        this.sampleRate <= 1 || sampleSequence % this.sampleRate === 0;
      if (mustEmit) {
        this.safeEmit({
          ...observation,
          sampleRate: this.sampleRate,
        });
      }
    } catch {
      // Telemetry is deliberately unable to affect cache correctness.
    }
  }

  flush(): void {
    try {
      for (const [key, aggregate] of this.aggregates) {
        this.flushOne(key, aggregate);
      }
    } catch {
      // A broken sink must not escape lifecycle cleanup.
    }
  }

  private flushMatchingSuccesses(error: CacheTelemetryObservation): void {
    for (const [key, aggregate] of this.aggregates) {
      if (aggregate.template.name === error.name) {
        this.flushOne(key, aggregate);
      }
    }
  }

  private flushOne(key: string, aggregate: Aggregate): void {
    this.aggregates.delete(key);
    const durationMs =
      aggregate.count > 0
        ? aggregate.totalDurationMs / aggregate.count
        : undefined;
    this.safeEmit({
      name: 'graphql_cache.aggregate',
      aggregatedEventName: aggregate.template.name,
      operationCategory: aggregate.template.operationCategory,
      outcome: aggregate.template.outcome,
      errorCode: aggregate.template.errorCode,
      count: aggregate.count,
      durationMs,
      sampleRate: 1,
    });
  }

  private safeEmit(observation: CacheTelemetryObservation): void {
    try {
      this.sink.emit(observation);
    } catch {
      // Failure isolation is part of the telemetry contract.
    }
  }
}

/** Adds allowlisted runtime dimensions and strips every unknown property. */
export class CacheTelemetryReporter implements CacheTelemetryObservationSink {
  private readonly context: CacheTelemetryContext;

  constructor(
    context: CacheTelemetryContext,
    private readonly sink: CacheTelemetrySink
  ) {
    this.context = {
      browserFamily: ['chromium', 'firefox', 'safari', 'other'].includes(
        context.browserFamily
      )
        ? context.browserFamily
        : 'other',
      browserVersion: /^\d{1,3}$/.test(context.browserVersion)
        ? context.browserVersion
        : 'unknown',
      appVersion: /^\d+\.\d+$/.test(context.appVersion)
        ? context.appVersion.slice(0, 16)
        : 'unknown',
      backend: 'turso-wasm-opfs',
      rolloutCohort: CACHE_ROLLOUT_COHORTS.includes(context.rolloutCohort)
        ? context.rolloutCohort
        : 'unknown',
    };
  }

  emit(input: CacheTelemetryObservation): void {
    try {
      const observation = sanitizeObservation(input);
      if (!observation) return;
      this.sink.emit(Object.freeze({ ...this.context, ...observation }));
    } catch {
      // Export failure cannot change request, transaction, or lifecycle state.
    }
  }
}

export const NOOP_CACHE_TELEMETRY: CacheTelemetryRecorderLike = Object.freeze({
  record: () => undefined,
  flush: () => undefined,
});

/** Wraps even an untrusted injected recorder in the correctness firewall. */
export function isolateCacheTelemetry(
  recorder: CacheTelemetryRecorderLike | undefined
): CacheTelemetryRecorderLike {
  if (!recorder) return NOOP_CACHE_TELEMETRY;
  return {
    record(observation): void {
      try {
        recorder.record(observation);
      } catch {
        // Injected sinks have the same failure-isolation contract as OTel.
      }
    },
    flush(): void {
      try {
        recorder.flush();
      } catch {
        // Cleanup remains independent from exporter behavior.
      }
    },
  };
}

export function operationCategoryForRequest(
  request: Pick<CacheRequest, 'kind'>
): CacheOperationCategory {
  return match(request.kind)
    .with('init', () => 'initialization' as const)
    .with(
      'read',
      'current-revision',
      'read-records-by-keys',
      'search',
      'people-search',
      'people-references',
      'people-sql',
      'contact-snapshot',
      'people-context',
      'entity-filter',
      'calendar-range',
      () => 'read' as const
    )
    .with(
      'write',
      'hydrate',
      'calendar-commit',
      'people-update',
      'contact-reconcile',
      () => 'write' as const
    )
    .with(
      'enqueue-optimistic-mutation',
      'claim-next-mutation',
      'defer-optimistic-write',
      'commit-optimistic-write',
      'rollback-optimistic-write',
      () => 'transaction' as const
    )
    .with(
      'inspect-query',
      'inspect-query-variants',
      'sync-lanes',
      () => 'inspection' as const
    )
    .with(
      'invalidate',
      'delete-records',
      'sync-fence',
      () => 'invalidation' as const
    )
    .with(
      'teardown',
      'clear',
      'current-storage-generation',
      'current-authority',
      'transition-authority',
      'inspect-mutations',
      () => 'lifecycle' as const
    )
    .with('sync-start', 'sync-stop', () => 'sync' as const)
    .exhaustive(() => 'lifecycle' as const);
}

export function isStorageTransactionRequest(
  request: Pick<CacheRequest, 'kind'>
): boolean {
  return [
    'write',
    'hydrate',
    'people-update',
    'calendar-commit',
    'enqueue-optimistic-mutation',
    'claim-next-mutation',
    'defer-optimistic-write',
    'commit-optimistic-write',
    'rollback-optimistic-write',
    'invalidate',
    'delete-records',
    'clear',
  ].includes(request.kind);
}

/** Classifies an error without retaining or exporting its message. */
export function classifyCacheError(error: unknown): CacheErrorCode {
  const message =
    error instanceof Error
      ? error.message.toLowerCase()
      : typeof error === 'string'
        ? error.toLowerCase()
        : '';
  if (message.includes('timeout')) return 'timeout';
  if (message.includes('quota') || /\bfull\b/.test(message))
    return 'opfs-quota';
  if (message.includes('opfs') && message.includes('unavailable')) {
    return 'opfs-unavailable';
  }
  if (message.includes('opfs') || message.includes('wal')) return 'opfs-io';
  if (message.includes('lock')) return 'lock';
  if (message.includes('owner epoch') || message.includes('owner-lost')) {
    return 'owner-lost';
  }
  if (message.includes('protocol') || message.includes('envelope')) {
    return 'protocol';
  }
  if (message.includes('transport') || message.includes('messageport')) {
    return 'transport';
  }
  if (message.includes('schema') || message.includes('namespace')) {
    return 'schema';
  }
  if (message.includes('integrity') || message.includes('corrupt')) {
    return 'integrity';
  }
  if (message.includes('reset required')) return 'storage-reset';
  if (message.includes('wasm')) return 'wasm-instantiate';
  if (message.includes('initializ') || message.includes('open')) {
    return 'initialization';
  }
  return 'unknown';
}

const ERROR_DETAIL_PATTERNS: ReadonlyArray<
  readonly [RegExp, CacheErrorDetail]
> = [
  [/out of memory|could not allocate|allocation failed|oom\b/, 'out-of-memory'],
  [/unreachable/, 'unreachable'],
  [/memory access out of bounds|out of bounds memory/, 'memory-out-of-bounds'],
  [/call stack|too much recursion|stack overflow/, 'stack-overflow'],
  [/indirect call|null function|function signature mismatch/, 'indirect-call'],
  [/worker (was )?terminated|worker.*(crash|died)/, 'worker-terminated'],
  [/failed to fetch|networkerror|load failed/, 'fetch-failed'],
  [/no space|disk (is )?full/, 'disk-full'],
];

function errorNameOf(error: unknown): CacheErrorName | undefined {
  const name =
    error instanceof Error || error instanceof DOMException
      ? error.name
      : typeof error === 'string'
        ? /^(\w+(?:Error|Exception))\b/.exec(error)?.[1]
        : undefined;
  if (name === undefined) return;
  return (CACHE_ERROR_NAMES as readonly string[]).includes(name)
    ? (name as CacheErrorName)
    : 'other';
}

function errorDetailOf(error: unknown): CacheErrorDetail | undefined {
  const message =
    error instanceof Error || error instanceof DOMException
      ? error.message.toLowerCase()
      : typeof error === 'string'
        ? error.toLowerCase()
        : '';
  if (!message) return;
  return (
    ERROR_DETAIL_PATTERNS.find(([pattern]) => pattern.test(message))?.[1] ??
    'other'
  );
}

/**
 * Describes a failure for cache telemetry: its class, its type, and the known
 * engine failure it names, each from a fixed list. The message never leaves.
 */
export function describeCacheError(
  error: unknown
): Pick<CacheTelemetryObservation, 'errorCode' | 'errorName' | 'errorDetail'> {
  const errorName = errorNameOf(error);
  const errorDetail = errorDetailOf(error);
  return {
    errorCode: classifyCacheError(error),
    ...(errorName === undefined ? {} : { errorName }),
    ...(errorDetail === undefined ? {} : { errorDetail }),
  };
}

export function resetReasonForError(error: unknown): CacheResetReason {
  const code = classifyCacheError(error);
  if (code === 'opfs-quota') return 'quota-failure';
  if (code === 'integrity') return 'integrity-failure';
  if (code === 'schema') return 'namespace-mismatch';
  if (code === 'owner-lost') return 'abrupt-owner-loss';
  return 'storage-reset-required';
}

export function browserCacheTelemetryContext(
  rolloutCohort: CacheRolloutCohort,
  userAgent = typeof navigator === 'undefined' ? '' : navigator.userAgent,
  appVersion = import.meta.env.__APP_VERSION__ ?? 'unknown'
): CacheTelemetryContext {
  const firefox = /Firefox\/(\d+(?:\.\d+)*)/i.exec(userAgent);
  const chromium = /(?:Chrome|Chromium)\/(\d+(?:\.\d+)*)/i.exec(userAgent);
  const safari =
    /Safari\//i.test(userAgent) && !chromium
      ? /Version\/(\d+(?:\.\d+)*)/i.exec(userAgent)
      : null;
  const match = firefox ?? chromium ?? safari;
  const browserFamily = firefox
    ? 'firefox'
    : chromium
      ? 'chromium'
      : safari
        ? 'safari'
        : 'other';
  const safeVersion = match?.[1]?.split('.')[0] ?? 'unknown';
  const appRelease = /^(\d+)\.(\d+)/.exec(appVersion);
  const safeAppVersion = appRelease
    ? `${appRelease[1]}.${appRelease[2]}`.slice(0, 16)
    : 'unknown';
  return {
    browserFamily,
    browserVersion: safeVersion,
    appVersion: safeAppVersion,
    backend: 'turso-wasm-opfs',
    rolloutCohort: CACHE_ROLLOUT_COHORTS.includes(rolloutCohort)
      ? rolloutCohort
      : 'unknown',
  };
}

export function isCacheTelemetryObservation(
  value: unknown
): value is CacheTelemetryObservation {
  if (typeof value !== 'object' || value === null) return false;
  const candidate = sanitizeObservation(value as CacheTelemetryObservation);
  if (!candidate) return false;
  return Object.keys(value).every((key) =>
    [
      'name',
      'aggregatedEventName',
      'operationCategory',
      'outcome',
      'errorCode',
      'errorName',
      'errorDetail',
      'resetReason',
      'ownerEvent',
      'unavailableReason',
      'persistence',
      'openOutcome',
      'schemaChange',
      'schemaResetReason',
      'schemaChangedTypes',
      'schemaDroppedRecords',
      'schemaIncompleteDocuments',
      'schemaRetiredOverlays',
      'schemaAdoptMs',
      'queueOutcome',
      'queueKept',
      'queueDropped',
      'queueDiagnosticsAvailability',
      'revisionCategory',
      'resetAttempt',
      'durationMs',
      'queryFingerprint',
      'queryTemplate',
      'bytes',
      'highWaterBytes',
      'usageBytes',
      'quotaBytes',
      'ratio',
      'count',
      'sampleRate',
      'queueDepth',
      'oldestAgeMs',
      'walFrames',
      'checkpointKind',
      'storageWrites',
      'storageWriteBytes',
      'storageWriteMs',
      'storageFlushes',
      'storageFlushMs',
      'commits',
      'commitMs',
      'requestKind',
      'queueWaitMs',
      'proofMs',
      'proofFailed',
      'prepareMs',
      'slices',
      'longestSliceMs',
      'writeCommitMs',
      'readsBetweenMs',
    ].includes(key)
  );
}
