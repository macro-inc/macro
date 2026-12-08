import { beforeEach, describe, expect, it, vi } from 'vitest';

const span = vi.hoisted(() => ({
  setAttr: vi.fn(),
  end: vi.fn(),
  run: vi.fn((callback: () => void) => callback()),
}));
const anonymousSpan = vi.hoisted(() => vi.fn(() => span));
const warn = vi.hoisted(() => vi.fn());

vi.mock('@macro-inc/observability', () => ({
  Telemetry: { anonymousSpan, warn },
}));

import {
  createOtelCacheTelemetrySink,
  emitNativeStorageResetRequired,
} from './telemetry-otel';

describe('cache OpenTelemetry sink', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('uses anonymous fixed-name spans and only schema attributes', () => {
    createOtelCacheTelemetrySink().emit({
      browserFamily: 'firefox',
      browserVersion: '151',
      appVersion: '0.1',
      backend: 'turso-wasm-opfs',
      rolloutCohort: 'treatment',
      name: 'graphql_cache.transaction',
      operationCategory: 'transaction',
      outcome: 'error',
      errorCode: 'opfs-quota',
      openOutcome: 'reset-corrupt',
      queueDiagnosticsAvailability: 'available',
      revisionCategory: 'optimistic-commit',
      resetAttempt: 'wipe-before-open',
      unavailableReason: 'files-busy',
      queueOutcome: 'kept',
      queueKept: 3,
      queueDropped: 0,
      queueDepth: 4,
      oldestAgeMs: 25,
      walFrames: 512,
      durationMs: 12,
    });

    expect(anonymousSpan).toHaveBeenCalledWith('graphql_cache.transaction');
    expect(Object.fromEntries(span.setAttr.mock.calls)).toEqual({
      'cache.browser_family': 'firefox',
      'cache.browser_version': '151',
      'cache.app_version': '0.1',
      'cache.backend': 'turso-wasm-opfs',
      'cache.rollout_cohort': 'treatment',
      'cache.operation_category': 'transaction',
      'cache.outcome': 'error',
      'cache.error_code': 'opfs-quota',
      'cache.open_outcome': 'reset-corrupt',
      'cache.queue_diagnostics_availability': 'available',
      'cache.revision_category': 'optimistic-commit',
      'cache.unavailable_reason': 'files-busy',
      'cache.reset_attempt': 'wipe-before-open',
      'cache.queue_outcome': 'kept',
      'cache.queue_kept': 3,
      'cache.queue_dropped': 0,
      'cache.duration_ms': 12,
      'cache.queue_depth': 4,
      'cache.oldest_age_ms': 25,
      'cache.wal_frames': 512,
    });
    expect(span.end).toHaveBeenCalledOnce();
  });

  it('exports a slow request with its kind and queue wait', () => {
    createOtelCacheTelemetrySink().emit({
      browserFamily: 'chromium',
      browserVersion: '152',
      appVersion: '0.1',
      backend: 'turso-wasm-opfs',
      rolloutCohort: 'treatment',
      name: 'graphql_cache.slow_request',
      operationCategory: 'read',
      requestKind: 'read',
      outcome: 'success',
      errorCode: 'none',
      queueWaitMs: 9_000,
      durationMs: 3,
      queueDepth: 1,
    });

    expect(anonymousSpan).toHaveBeenCalledWith('graphql_cache.slow_request');
    expect(Object.fromEntries(span.setAttr.mock.calls)).toMatchObject({
      'cache.operation_category': 'read',
      'cache.request_kind': 'read',
      'cache.queue_wait_ms': 9_000,
      'cache.duration_ms': 3,
      'cache.queue_depth': 1,
    });
    expect(span.end).toHaveBeenCalledOnce();
  });

  it('exports the proof time and failure of a write, and where its slices spent their time', () => {
    createOtelCacheTelemetrySink().emit({
      browserFamily: 'chromium',
      browserVersion: '152',
      appVersion: '0.1',
      backend: 'turso-wasm-opfs',
      rolloutCohort: 'treatment',
      name: 'graphql_cache.slow_request',
      operationCategory: 'write',
      requestKind: 'write',
      outcome: 'success',
      errorCode: 'none',
      queueWaitMs: 0,
      durationMs: 5,
      queueDepth: 0,
      proofMs: 3,
      proofFailed: true,
      prepareMs: 30,
      slices: 3,
      longestSliceMs: 12,
      writeCommitMs: 25,
      readsBetweenMs: 900,
    });

    expect(Object.fromEntries(span.setAttr.mock.calls)).toMatchObject({
      'cache.proof_ms': 3,
      'cache.proof_failed': true,
      'cache.write.prepare_ms': 30,
      'cache.write.slices': 3,
      'cache.write.longest_slice_ms': 12,
      'cache.write.commit_ms': 25,
      'cache.write.reads_between_ms': 900,
    });
  });

  it('exports a slow execution as a correlated warning without SQL or parameters', () => {
    createOtelCacheTelemetrySink().emit({
      browserFamily: 'firefox',
      browserVersion: '151',
      appVersion: '0.1',
      backend: 'turso-wasm-opfs',
      rolloutCohort: 'unknown',
      name: 'graphql_cache.slow_query',
      operationCategory: 'storage',
      queryFingerprint: 'a430d84680aabd0b',
      durationMs: 201,
      outcome: 'success',
      storageWrites: 2,
      storageWriteBytes: 8_240,
      storageWriteMs: 1.5,
      storageFlushes: 1,
      storageFlushMs: 198,
    });

    expect(anonymousSpan).toHaveBeenCalledWith('graphql_cache.slow_query');
    expect(span.run).toHaveBeenCalledOnce();
    // The COMMIT's time splits into its WAL append and its flush.
    expect(warn).toHaveBeenCalledExactlyOnceWith('graphql_cache.slow_query', {
      'db.system.name': 'sqlite',
      'db.query.fingerprint': 'a430d84680aabd0b',
      'cache.backend': 'turso-wasm-opfs',
      'cache.duration_ms': 201,
      'cache.outcome': 'success',
      'cache.slow_query_threshold_ms': 200,
      'cache.storage.writes': 2,
      'cache.storage.write_bytes': 8_240,
      'cache.storage.write_ms': 1.5,
      'cache.storage.flushes': 1,
      'cache.storage.flush_ms': 198,
    });
    expect(Object.fromEntries(span.setAttr.mock.calls)).toMatchObject({
      'cache.storage.flushes': 1,
      'cache.storage.flush_ms': 198,
    });
    expect(span.end).toHaveBeenCalledOnce();
  });

  it('exports the first report of a template as db.query.text', () => {
    createOtelCacheTelemetrySink().emit({
      browserFamily: 'chromium',
      browserVersion: '142',
      appVersion: '0.1',
      backend: 'turso-wasm-opfs',
      rolloutCohort: 'unknown',
      name: 'graphql_cache.slow_query',
      operationCategory: 'storage',
      queryFingerprint: '92389d1ea869911c',
      queryTemplate: 'COMMIT',
      durationMs: 640,
      outcome: 'success',
    });

    expect(Object.fromEntries(span.setAttr.mock.calls)).toMatchObject({
      'db.query.fingerprint': '92389d1ea869911c',
      'db.query.text': 'COMMIT',
    });
    expect(warn).toHaveBeenCalledExactlyOnceWith(
      'graphql_cache.slow_query',
      expect.objectContaining({
        'db.query.fingerprint': '92389d1ea869911c',
        'db.query.text': 'COMMIT',
      })
    );
  });

  it('ends the slow-query span even if logging throws', () => {
    warn.mockImplementationOnce(() => {
      throw new Error('logger unavailable');
    });
    expect(() =>
      createOtelCacheTelemetrySink().emit({
        browserFamily: 'other',
        browserVersion: 'unknown',
        appVersion: 'unknown',
        backend: 'turso-wasm-opfs',
        rolloutCohort: 'unknown',
        name: 'graphql_cache.slow_query',
        operationCategory: 'storage',
        durationMs: 201,
        outcome: 'error',
      })
    ).not.toThrow();
    expect(span.end).toHaveBeenCalledOnce();
  });

  it('isolates Telemetry failures', () => {
    anonymousSpan.mockImplementationOnce(() => {
      throw new Error('provider unavailable');
    });
    expect(() =>
      createOtelCacheTelemetrySink().emit({
        browserFamily: 'other',
        browserVersion: 'unknown',
        appVersion: 'unknown',
        backend: 'turso-wasm-opfs',
        rolloutCohort: 'unknown',
        name: 'graphql_cache.db_ready',
        operationCategory: 'initialization',
      })
    ).not.toThrow();
  });

  it('exports native storage_reset_required with browser-parity attributes and allowlists values', () => {
    emitNativeStorageResetRequired({
      epoch: 1,
      resetReason: 'storage-reset-required',
      openOutcome: 'reset-storage-uncertain',
    });

    expect(anonymousSpan).toHaveBeenCalledWith(
      'graphql_cache.storage_reset_required'
    );
    expect(Object.fromEntries(span.setAttr.mock.calls)).toEqual({
      'cache.backend': 'turso-native',
      'cache.operation_category': 'storage',
      'cache.outcome': 'error',
      'cache.error_code': 'storage-reset',
      'cache.reset_reason': 'storage-reset-required',
      'cache.open_outcome': 'reset-storage-uncertain',
    });
    expect(span.end).toHaveBeenCalledOnce();

    vi.clearAllMocks();
    emitNativeStorageResetRequired({
      epoch: 2,
      resetReason: 'namespace-mismatch',
      openOutcome: 'reset-incompatible',
    });
    expect(Object.fromEntries(span.setAttr.mock.calls)).toMatchObject({
      'cache.error_code': 'schema',
      'cache.reset_reason': 'namespace-mismatch',
      'cache.open_outcome': 'reset-incompatible',
    });

    vi.clearAllMocks();
    emitNativeStorageResetRequired({
      epoch: 3,
      resetReason: 'unexpected-detail-text',
      openOutcome: 'not-a-valid-outcome',
    });
    expect(Object.fromEntries(span.setAttr.mock.calls)).toEqual({
      'cache.backend': 'turso-native',
      'cache.operation_category': 'storage',
      'cache.outcome': 'error',
      'cache.error_code': 'storage-reset',
      'cache.reset_reason': 'storage-reset-required',
    });
    expect(span.end).toHaveBeenCalledOnce();
  });
});
