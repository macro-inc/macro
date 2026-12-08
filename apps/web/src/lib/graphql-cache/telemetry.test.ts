import { describe, expect, it } from 'vitest';
// Written by the engine's excerpt; `query_telemetry/test.rs` checks it.
import engineExcerpt from '../../../../../crates/local_cache/cache_turso/src/query_telemetry/excerpt.json';
import {
  browserCacheTelemetryContext,
  type CacheTelemetryEnvelope,
  type CacheTelemetryObservation,
  CacheTelemetryRecorder,
  CacheTelemetryReporter,
  classifyCacheError,
  describeCacheError,
  isCacheTelemetryObservation,
  isolateCacheTelemetry,
  operationCategoryForRequest,
  resetReasonForError,
  SLOW_QUERY_TEMPLATE_BYTES,
} from './telemetry';

describe('cache telemetry privacy contract', () => {
  it('exports only fixed names, classifications, measurements, and allowlisted dimensions', () => {
    const events: CacheTelemetryEnvelope[] = [];
    const reporter = new CacheTelemetryReporter(
      browserCacheTelemetryContext(
        'treatment',
        'Mozilla/5.0 Firefox/151.0 secret-user-fragment',
        '0.1.0+abc123'
      ),
      { emit: (event) => events.push(event) }
    );
    const hostile = {
      name: 'graphql_cache.host_request',
      operationCategory: 'read',
      outcome: 'hit',
      durationMs: 4,
      scope: 'scope-secret',
      entityId: 'doc-secret',
      userId: 'user-secret',
      query: 'query Secret { document(id: "doc-secret") { id } }',
      variables: { token: 'secret-token' },
      result: { private: true },
    } as unknown as CacheTelemetryObservation;

    reporter.emit(hostile);

    expect(events).toEqual([
      {
        browserFamily: 'firefox',
        browserVersion: '151',
        appVersion: '0.1',
        backend: 'turso-wasm-opfs',
        rolloutCohort: 'treatment',
        name: 'graphql_cache.host_request',
        operationCategory: 'read',
        outcome: 'hit',
        durationMs: 4,
      },
    ]);
    const serialized = JSON.stringify(events);
    for (const forbidden of [
      'scope-secret',
      'doc-secret',
      'user-secret',
      'query Secret',
      'secret-token',
      'private',
    ]) {
      expect(serialized).not.toContain(forbidden);
    }
  });

  it('exports queue diagnostics and open outcomes without IDs or payloads', () => {
    const events: CacheTelemetryEnvelope[] = [];
    const reporter = new CacheTelemetryReporter(
      browserCacheTelemetryContext('treatment'),
      { emit: (event) => events.push(event) }
    );
    reporter.emit({
      name: 'graphql_cache.queue_diagnostics',
      operationCategory: 'queue',
      outcome: 'success',
      errorCode: 'none',
      openOutcome: 'reset-corrupt',
      queueDiagnosticsAvailability: 'available',
      revisionCategory: 'authoritative-write',
      resetAttempt: 'wipe-before-open',
      queueOutcome: 'partial',
      queueKept: 2,
      queueDropped: 1,
      queueDepth: 3,
      oldestAgeMs: 42,
      walFrames: 700,
      scope: 'private-scope',
      mutationId: 'private-mutation',
      query: 'mutation Private { private }',
    } as unknown as CacheTelemetryObservation);

    expect(events).toEqual([
      expect.objectContaining({
        name: 'graphql_cache.queue_diagnostics',
        openOutcome: 'reset-corrupt',
        queueDiagnosticsAvailability: 'available',
        revisionCategory: 'authoritative-write',
        resetAttempt: 'wipe-before-open',
        queueOutcome: 'partial',
        queueKept: 2,
        queueDropped: 1,
        queueDepth: 3,
        oldestAgeMs: 42,
        walFrames: 700,
      }),
    ]);
    expect(JSON.stringify(events)).not.toMatch(
      /private-scope|private-mutation|mutation Private/
    );
  });

  it('exports an open schema change and drops unknown tiers and reasons', () => {
    const events: CacheTelemetryEnvelope[] = [];
    const reporter = new CacheTelemetryReporter(
      browserCacheTelemetryContext('treatment'),
      { emit: (event) => events.push(event) }
    );
    reporter.emit({
      name: 'graphql_cache.schema_init',
      operationCategory: 'initialization',
      outcome: 'success',
      schemaChange: 'reset',
      schemaResetReason: 'roots',
      schemaChangedTypes: 0,
      schemaDroppedRecords: 1200,
      schemaIncompleteDocuments: 0,
      schemaRetiredOverlays: 3,
      schemaAdoptMs: 250,
    });
    reporter.emit({
      name: 'graphql_cache.schema_init',
      operationCategory: 'initialization',
      outcome: 'success',
      schemaChange: 'GraphqlSecretType',
      schemaResetReason: 'private',
    } as unknown as CacheTelemetryObservation);

    expect(events[0]).toEqual(
      expect.objectContaining({
        schemaChange: 'reset',
        schemaResetReason: 'roots',
        schemaChangedTypes: 0,
        schemaDroppedRecords: 1200,
        schemaIncompleteDocuments: 0,
        schemaRetiredOverlays: 3,
        schemaAdoptMs: 250,
      })
    );
    expect(events[1]).not.toHaveProperty('schemaChange');
    expect(events[1]).not.toHaveProperty('schemaResetReason');
  });

  it('exports the reset of a schema change whose own tier failed', () => {
    const events: CacheTelemetryEnvelope[] = [];
    const reporter = new CacheTelemetryReporter(
      browserCacheTelemetryContext('treatment'),
      { emit: (event) => events.push(event) }
    );
    reporter.emit({
      name: 'graphql_cache.schema_init',
      operationCategory: 'initialization',
      outcome: 'success',
      schemaChange: 'reset',
      schemaResetReason: 'failed',
    });

    expect(events[0]).toEqual(
      expect.objectContaining({
        schemaChange: 'reset',
        schemaResetReason: 'failed',
      })
    );
  });

  it('exports a slow request with its fixed kind and wait, and drops an unknown kind', () => {
    const events: CacheTelemetryEnvelope[] = [];
    const reporter = new CacheTelemetryReporter(
      browserCacheTelemetryContext('treatment'),
      { emit: (event) => events.push(event) }
    );
    const slowRequest = {
      name: 'graphql_cache.slow_request',
      operationCategory: 'write',
      requestKind: 'hydrate',
      outcome: 'success',
      errorCode: 'none',
      queueWaitMs: 40,
      durationMs: 1_200,
      queueDepth: 2,
      proofMs: 4,
      proofFailed: true,
      prepareMs: 30,
      slices: 3,
      longestSliceMs: 12,
      writeCommitMs: 25,
      readsBetweenMs: 900,
    } as const;
    expect(isCacheTelemetryObservation(slowRequest)).toBe(true);
    reporter.emit(slowRequest);
    reporter.emit({
      ...slowRequest,
      requestKind: 'query Private { private }',
    } as unknown as CacheTelemetryObservation);

    expect(events).toEqual([
      expect.objectContaining(slowRequest),
      expect.not.objectContaining({ requestKind: expect.anything() }),
    ]);
    expect(JSON.stringify(events)).not.toContain('Private');
  });

  it('exports why the cache failed closed from a fixed list', () => {
    const events: CacheTelemetryEnvelope[] = [];
    const reporter = new CacheTelemetryReporter(
      browserCacheTelemetryContext('treatment'),
      { emit: (event) => events.push(event) }
    );
    const failedClosed = {
      name: 'graphql_cache.owner',
      operationCategory: 'lifecycle',
      outcome: 'error',
      ownerEvent: 'owner-lock-unavailable',
      errorCode: 'lock',
      unavailableReason: 'holder-kept',
    } as const;
    // The coordinator's event crosses the relay to the page.
    expect(isCacheTelemetryObservation(failedClosed)).toBe(true);
    reporter.emit(failedClosed);
    reporter.emit({
      ...failedClosed,
      unavailableReason: 'another build keeps the database',
    } as unknown as CacheTelemetryObservation);

    expect(events).toEqual([
      expect.objectContaining(failedClosed),
      expect.not.objectContaining({ unavailableReason: expect.anything() }),
    ]);
  });

  it('rejects relay payloads with unknown fields or ad-hoc names', () => {
    expect(
      isCacheTelemetryObservation({
        name: 'graphql_cache.read',
        operationCategory: 'read',
        outcome: 'miss',
      })
    ).toBe(true);
    expect(
      isCacheTelemetryObservation({
        name: 'graphql_cache.read',
        operationCategory: 'read',
        query: '{ secret }',
      })
    ).toBe(false);
    expect(
      isCacheTelemetryObservation({
        name: 'graphql_cache.dynamic.secret',
        operationCategory: 'read',
      })
    ).toBe(false);
  });

  it('uses a payload-free exhaustive error taxonomy', () => {
    expect(classifyCacheError(new Error('OPFS quota full: doc-123'))).toBe(
      'opfs-quota'
    );
    expect(classifyCacheError(new Error('owner epoch 3 was lost'))).toBe(
      'owner-lost'
    );
    expect(classifyCacheError(new Error('corrupt postcard for User:1'))).toBe(
      'integrity'
    );
    expect(resetReasonForError(new Error('namespace mismatch: private'))).toBe(
      'namespace-mismatch'
    );
    expect(classifyCacheError({ private: 'not stringified' })).toBe('unknown');
  });

  it('maps every request kind to an allowlisted operation category', () => {
    const cases = {
      init: 'initialization',
      read: 'read',
      'read-records-by-keys': 'read',
      search: 'read',
      write: 'write',
      'enqueue-optimistic-mutation': 'transaction',
      'inspect-query-variants': 'inspection',
      'inspect-query': 'inspection',
      'claim-next-mutation': 'transaction',
      'defer-optimistic-write': 'transaction',
      'commit-optimistic-write': 'transaction',
      'rollback-optimistic-write': 'transaction',
      invalidate: 'invalidation',
      'delete-records': 'invalidation',
      teardown: 'lifecycle',
      clear: 'lifecycle',
      'sync-start': 'sync',
      'sync-stop': 'sync',
    } as const;

    for (const [kind, expected] of Object.entries(cases)) {
      expect(operationCategoryForRequest({ kind } as never)).toBe(expected);
    }
  });
});

describe('cache telemetry sampling and failure isolation', () => {
  it('never samples or aggregates slow SQL executions and strips query payloads', () => {
    const events: CacheTelemetryEnvelope[] = [];
    const recorder = new CacheTelemetryRecorder(
      new CacheTelemetryReporter(browserCacheTelemetryContext('treatment'), {
        emit: (event) => events.push(event),
      })
    );
    for (let i = 0; i < 3; i++) {
      recorder.record({
        name: 'graphql_cache.slow_query',
        operationCategory: 'storage',
        durationMs: 201,
        queryFingerprint: 'a430d84680aabd0b',
        outcome: i === 0 ? 'error' : 'success',
        sql: 'SELECT private-data',
        parameters: ['secret'],
        result: ['secret'],
      } as unknown as CacheTelemetryObservation);
    }
    recorder.flush();
    expect(events).toHaveLength(3);
    for (const event of events) {
      expect(event).toMatchObject({
        name: 'graphql_cache.slow_query',
        durationMs: 201,
        queryFingerprint: 'a430d84680aabd0b',
      });
      expect(
        isCacheTelemetryObservation({
          name: event.name,
          operationCategory: event.operationCategory,
          queryFingerprint: event.queryFingerprint,
          durationMs: event.durationMs,
        })
      ).toBe(true);
    }
    expect(JSON.stringify(events)).not.toMatch(/private-data|secret/);
    recorder.record({
      name: 'graphql_cache.slow_query',
      operationCategory: 'storage',
      queryFingerprint: 'SELECT private-data',
    });
    expect(events[3]).not.toHaveProperty('queryFingerprint');
  });

  it('keeps a bounded query template only on a fingerprinted slow query', () => {
    const events: CacheTelemetryObservation[] = [];
    const recorder = new CacheTelemetryRecorder({
      emit: (event) => events.push(event),
    });
    const template = 'SELECT value FROM records WHERE id IN (?, ?)';
    // 13 bytes before the placeholders, 11 UTF-16 code units: the euro sign is
    // one code unit and three bytes.
    const atBound = `SELECT '\u20ac' ${'?'.repeat(SLOW_QUERY_TEMPLATE_BYTES - 13)}`;
    // Fingerprints are FNV-1a 64 of each text, computed outside the app.
    const slow = {
      name: 'graphql_cache.slow_query',
      operationCategory: 'storage',
      durationMs: 201,
      queryFingerprint: '9cd1640cd0470612',
      outcome: 'success',
    } as const;
    recorder.record({ ...slow, queryTemplate: template });
    recorder.record({
      ...slow,
      queryFingerprint: 'b3bc1686d062852e',
      queryTemplate: '?'.repeat(SLOW_QUERY_TEMPLATE_BYTES + 1),
    });
    recorder.record({
      ...slow,
      queryFingerprint: 'd57c0b70dcf2fe56',
      queryTemplate: atBound,
    });
    // Within the bound in UTF-16 code units, over it in UTF-8.
    recorder.record({
      ...slow,
      queryFingerprint: 'b4c5d9c770e64c6b',
      queryTemplate: `${atBound}?`,
    });
    recorder.record({
      ...slow,
      queryFingerprint: '8351823baa0f2325',
      queryTemplate: '\u20ac'.repeat(SLOW_QUERY_TEMPLATE_BYTES / 2),
    });
    // A fingerprint with leading zeros, which the hex form keeps.
    recorder.record({
      ...slow,
      queryFingerprint: '006a3b7abe35ee7b',
      queryTemplate: 'SELECT 2652583577',
    });
    // The empty text beside its own fingerprint, the FNV offset basis.
    recorder.record({
      ...slow,
      queryFingerprint: 'cbf29ce484222325',
      queryTemplate: '',
    });
    // Text that is not what the fingerprint was taken from: expanded SQL.
    recorder.record({
      ...slow,
      queryTemplate: 'SELECT value FROM records WHERE id IN (1, 2)',
    });
    recorder.record({
      ...slow,
      queryFingerprint: 'not-a-fingerprint',
      queryTemplate: template,
    });
    recorder.record({
      name: 'graphql_cache.wal_checkpoint',
      operationCategory: 'storage',
      queryFingerprint: '9cd1640cd0470612',
      queryTemplate: template,
    });
    recorder.flush();
    expect(events.map((event) => event.queryTemplate)).toEqual([
      template,
      undefined,
      atBound,
      undefined,
      undefined,
      'SELECT 2652583577',
      undefined,
      undefined,
      undefined,
      undefined,
    ]);
    expect(
      isCacheTelemetryObservation({ ...slow, queryTemplate: template })
    ).toBe(true);
  });

  it('keeps the engine excerpt of a long template and drops look-alikes', () => {
    const events: CacheTelemetryObservation[] = [];
    const recorder = new CacheTelemetryRecorder({
      emit: (event) => events.push(event),
    });
    const slow = {
      name: 'graphql_cache.slow_query',
      operationCategory: 'storage',
      durationMs: 201,
      queryFingerprint: engineExcerpt.fingerprint,
      outcome: 'success',
    } as const;
    recorder.record({ ...slow, queryTemplate: engineExcerpt.template });
    // A marker naming a length within the bound is not an excerpt.
    recorder.record({
      ...slow,
      queryTemplate: 'SELECT 1 /* 100 bytes */ FROM records',
    });
    // The marker of a long template, with halves of the wrong size.
    recorder.record({
      ...slow,
      queryTemplate: engineExcerpt.template.slice(64),
    });
    // The right halves around a length the engine would not have shortened.
    recorder.record({
      ...slow,
      queryTemplate: engineExcerpt.template.replace(
        ' /* 12050 bytes */ ',
        ' /* 8192 bytes */ '
      ),
    });
    // The engine writes no leading zeros.
    recorder.record({
      ...slow,
      queryTemplate: engineExcerpt.template.replace('12050', '012050'),
    });
    // Marker-like comments in the template before the engine's own marker,
    // sharing a space: one names a short length, one a long one.
    const comments = 'S /* 100 bytes */ /* 9999 bytes */ ';
    const commented = `${comments}${engineExcerpt.template.slice(comments.length)}`;
    recorder.record({ ...slow, queryTemplate: commented });
    // A comment ending the head, whose closing space is the marker's opening
    // one: a search that does not overlap matches would never see the marker.
    const decoy = ' /* 9999 bytes */';
    const marker = engineExcerpt.template.indexOf(' /* 12050 bytes */ ');
    const adjacent = `${engineExcerpt.template.slice(0, marker - decoy.length)}${decoy}${engineExcerpt.template.slice(marker)}`;
    recorder.record({ ...slow, queryTemplate: adjacent });
    recorder.flush();
    expect(events.map((event) => event.queryTemplate)).toEqual([
      engineExcerpt.template,
      undefined,
      undefined,
      undefined,
      undefined,
      commented,
      adjacent,
    ]);
  });

  it('never samples or aggregates slow requests and drops an invalid queue wait', () => {
    const events: CacheTelemetryObservation[] = [];
    const recorder = new CacheTelemetryRecorder(
      { emit: (event) => events.push(event) },
      100,
      50
    );
    const slowRequest = {
      name: 'graphql_cache.slow_request',
      operationCategory: 'read',
      requestKind: 'read',
      outcome: 'success',
      errorCode: 'none',
      durationMs: 3,
      queueDepth: 1,
    } as const;
    for (const queueWaitMs of [1_500, 1_500, -1, Number.NaN, 7_200_000]) {
      recorder.record({ ...slowRequest, queueWaitMs });
    }
    recorder.flush();

    expect(events).toEqual([
      { ...slowRequest, queueWaitMs: 1_500 },
      { ...slowRequest, queueWaitMs: 1_500 },
      slowRequest,
      slowRequest,
      { ...slowRequest, queueWaitMs: 3_600_000 },
    ]);
  });

  it('uses weighted aggregates, independent event sampling, and unsampled errors', () => {
    const observations: CacheTelemetryObservation[] = [];
    const recorder = new CacheTelemetryRecorder(
      { emit: (event) => observations.push(event) },
      10,
      100
    );
    recorder.record({
      name: 'graphql_cache.read',
      operationCategory: 'read',
      outcome: 'hit',
      durationMs: 10,
      count: 2,
    });
    recorder.record({
      name: 'graphql_cache.read',
      operationCategory: 'read',
      outcome: 'hit',
      durationMs: 20,
      count: 3,
    });
    for (let index = 0; index < 10; index++) {
      for (const outcome of ['hit', 'miss'] as const) {
        recorder.record({
          name: 'graphql_cache.read',
          operationCategory: 'read',
          outcome,
          durationMs: index,
        });
      }
    }
    recorder.record({
      name: 'graphql_cache.transaction',
      operationCategory: 'transaction',
      outcome: 'error',
      errorCode: 'opfs-io',
    });
    recorder.flush();

    const hitAggregate = observations.find(
      (event) =>
        event.name === 'graphql_cache.aggregate' && event.outcome === 'hit'
    );
    expect(hitAggregate).toMatchObject({
      aggregatedEventName: 'graphql_cache.read',
      count: 15,
      durationMs: 8.333333333333334,
      sampleRate: 1,
    });
    expect(
      observations.filter(
        (event) =>
          event.name === 'graphql_cache.read' && event.sampleRate === 10
      )
    ).toHaveLength(2);
    expect(
      observations.find((event) => event.name === 'graphql_cache.transaction')
    ).toMatchObject({ outcome: 'error', sampleRate: 1 });
    expect(
      observations.filter(
        (event) =>
          event.name === 'graphql_cache.aggregate' &&
          event.aggregatedEventName === 'graphql_cache.transaction'
      )
    ).toEqual([]);
  });

  it('flushes matching pending successes before each raw error', () => {
    const observations: CacheTelemetryObservation[] = [];
    const recorder = new CacheTelemetryRecorder({
      emit: (event) => observations.push(event),
    });
    for (let index = 0; index < 149; index++) {
      recorder.record({
        name: 'graphql_cache.transaction',
        operationCategory: 'transaction',
        outcome: 'success',
      });
    }
    for (let index = 0; index < 2; index++) {
      recorder.record({
        name: 'graphql_cache.transaction',
        operationCategory: 'transaction',
        outcome: 'error',
        errorCode: 'opfs-io',
      });
    }

    const aggregates = observations.filter(
      (event) =>
        event.name === 'graphql_cache.aggregate' &&
        event.aggregatedEventName === 'graphql_cache.transaction'
    );
    expect(
      aggregates.reduce((total, event) => total + (event.count ?? 0), 0)
    ).toBe(149);
    const firstErrorIndex = observations.findIndex(
      (event) =>
        event.name === 'graphql_cache.transaction' && event.outcome === 'error'
    );
    expect(observations[firstErrorIndex - 1]).toMatchObject({
      name: 'graphql_cache.aggregate',
      count: 49,
    });
    expect(
      observations.filter(
        (event) =>
          event.name === 'graphql_cache.transaction' &&
          event.outcome === 'error' &&
          event.sampleRate === 1
      )
    ).toHaveLength(2);
  });

  it('never lets a throwing sink or injected recorder change the caller outcome', () => {
    const recorder = new CacheTelemetryRecorder({
      emit: () => {
        throw new Error('exporter secret failure');
      },
    });
    const reporter = new CacheTelemetryReporter(
      browserCacheTelemetryContext('unknown'),
      {
        emit: () => {
          throw new Error('otel down');
        },
      }
    );

    expect(() =>
      recorder.record({
        name: 'graphql_cache.db_ready',
        operationCategory: 'initialization',
        outcome: 'success',
      })
    ).not.toThrow();
    expect(() =>
      reporter.emit({
        name: 'graphql_cache.reset_wipe',
        operationCategory: 'storage',
        outcome: 'error',
      })
    ).not.toThrow();
    expect(() => recorder.flush()).not.toThrow();

    const injected = isolateCacheTelemetry({
      record: () => {
        throw new Error('injected record failed');
      },
      flush: () => {
        throw new Error('injected flush failed');
      },
    });
    expect(() =>
      injected.record({
        name: 'graphql_cache.owner',
        operationCategory: 'lifecycle',
      })
    ).not.toThrow();
    expect(() => injected.flush()).not.toThrow();
  });

  it('bounds invalid numbers and unsafe runtime dimensions', () => {
    const events: CacheTelemetryEnvelope[] = [];
    const reporter = new CacheTelemetryReporter(
      browserCacheTelemetryContext(
        'override',
        'Mozilla/5.0 Chrome/145.0.7632.6',
        'user@example.com/private'
      ),
      { emit: (event) => events.push(event) }
    );
    reporter.emit({
      name: 'graphql_cache.origin_storage_pressure',
      operationCategory: 'storage',
      usageBytes: -1,
      quotaBytes: Number.POSITIVE_INFINITY,
      ratio: 7,
    });

    expect(events[0]).toMatchObject({
      browserFamily: 'chromium',
      browserVersion: '145',
      appVersion: 'unknown',
      ratio: 1,
    });
    expect(events[0]).not.toHaveProperty('usageBytes');
    expect(events[0]).not.toHaveProperty('quotaBytes');

    const hostileContextEvents: CacheTelemetryEnvelope[] = [];
    new CacheTelemetryReporter(
      {
        browserFamily: 'private-user' as never,
        browserVersion: '151.0 user-secret',
        appVersion: 'private@example.com',
        backend: 'private-backend' as never,
        rolloutCohort: 'private-cohort' as never,
      },
      { emit: (event) => hostileContextEvents.push(event) }
    ).emit({
      name: 'graphql_cache.owner',
      operationCategory: 'lifecycle',
    });
    expect(hostileContextEvents[0]).toMatchObject({
      browserFamily: 'other',
      browserVersion: 'unknown',
      appVersion: 'unknown',
      backend: 'turso-wasm-opfs',
      rolloutCohort: 'unknown',
    });
    expect(JSON.stringify(hostileContextEvents)).not.toContain('private');
  });
});

describe('describeCacheError', () => {
  it('names engine failures from fixed lists without exporting the message', () => {
    const trap = new Error('unreachable executed in macro|user@example.com');
    trap.name = 'RuntimeError';
    expect(describeCacheError(trap)).toEqual({
      errorCode: 'unknown',
      errorName: 'RuntimeError',
      errorDetail: 'unreachable',
    });
    expect(
      describeCacheError(
        'RangeError: WebAssembly.Memory(): could not allocate memory'
      )
    ).toEqual({
      errorCode: 'unknown',
      errorName: 'RangeError',
      errorDetail: 'out-of-memory',
    });
    expect(
      describeCacheError(
        new DOMException('no space left', 'QuotaExceededError')
      )
    ).toMatchObject({
      errorName: 'QuotaExceededError',
      errorDetail: 'disk-full',
    });
  });

  it('reduces unknown types and messages to other', () => {
    const custom = new Error('/home/someone/private/path.db is busy');
    custom.name = 'PathBusyError';
    expect(describeCacheError(custom)).toEqual({
      errorCode: 'unknown',
      errorName: 'other',
      errorDetail: 'other',
    });
    expect(describeCacheError(undefined)).toEqual({ errorCode: 'unknown' });
  });

  it('exports storage writes, flushes and COMMITs, and drops an unknown checkpoint kind', () => {
    const storageIo = {
      name: 'graphql_cache.storage_io',
      operationCategory: 'storage',
      outcome: 'success',
      commits: 12,
      commitMs: 30.5,
      storageWrites: 14,
      storageWriteBytes: 57_680,
      storageWriteMs: 3.25,
      storageFlushes: 13,
      storageFlushMs: 22.75,
    } satisfies CacheTelemetryObservation;
    const capped = {
      name: 'graphql_cache.wal_checkpoint',
      operationCategory: 'storage',
      checkpointKind: 'capped',
      outcome: 'success',
      durationMs: 300,
      walFrames: 10_002,
      count: 10_002,
      storageWrites: 40,
      storageWriteBytes: 40_968_192,
      storageWriteMs: 180,
      storageFlushes: 2,
      storageFlushMs: 20,
    } satisfies CacheTelemetryObservation;
    expect(isCacheTelemetryObservation(storageIo)).toBe(true);
    expect(isCacheTelemetryObservation(capped)).toBe(true);
    const events: CacheTelemetryEnvelope[] = [];
    const reporter = new CacheTelemetryReporter(
      browserCacheTelemetryContext('treatment'),
      { emit: (event) => events.push(event) }
    );
    reporter.emit(storageIo);
    reporter.emit(capped);
    reporter.emit({
      ...capped,
      checkpointKind: 'secret' as never,
      storageFlushes: -1,
    });
    expect(events).toEqual([
      expect.objectContaining(storageIo),
      expect.objectContaining(capped),
      expect.not.objectContaining({ checkpointKind: expect.anything() }),
    ]);
    expect(events[2]).not.toHaveProperty('storageFlushes');
  });

  it('keeps the new fields inside the exported allowlist', () => {
    expect(
      isCacheTelemetryObservation({
        name: 'graphql_cache.db_ready',
        operationCategory: 'initialization',
        outcome: 'error',
        errorName: 'RuntimeError',
        errorDetail: 'unreachable',
      })
    ).toBe(true);
    const events: CacheTelemetryEnvelope[] = [];
    const reporter = new CacheTelemetryReporter(
      browserCacheTelemetryContext(
        'treatment',
        'Mozilla/5.0 Firefox/151.0',
        '1'
      ),
      { emit: (event) => events.push(event) }
    );
    const recorder = new CacheTelemetryRecorder(reporter);
    recorder.record({
      name: 'graphql_cache.db_ready',
      operationCategory: 'initialization',
      outcome: 'error',
      errorName: 'secret message' as never,
      errorDetail: 'secret message' as never,
    });
    recorder.flush();
    expect(events.at(-1)).not.toHaveProperty('errorName');
    expect(events.at(-1)).not.toHaveProperty('errorDetail');
  });
});
