import { readFileSync } from 'node:fs';
import { dirname, resolve } from 'node:path';
import { fileURLToPath } from 'node:url';
import { describe, expect, it } from 'vitest';
import { INITIAL_CACHE_REVISION } from '../protocol';
import {
  CACHE_COORDINATOR_PROTOCOL_VERSION,
  CACHE_STORAGE_VERSION,
  cacheDatabaseIdentity,
  databaseOwnerLockName,
  isCachePush,
  isCacheRequest,
  isCacheResponse,
  isStaleCacheDatabaseIdentity,
  tabIdFromLivenessLockName,
  tabLivenessLockName,
  UNVERSIONED_STORAGE_VERSION,
  validateCleanupToPageEnvelope,
  validateCoordinatorToEngineEnvelope,
  validateCoordinatorToTabEnvelope,
  validateEngineToCoordinatorEnvelope,
  validatePageToCleanupEnvelope,
  validatePageToEngineEnvelope,
  validateTabToCoordinatorEnvelope,
} from './coordinator-protocol';

describe('authored task recipe protocol', () => {
  const request = {
    id: 1,
    kind: 'enqueue-optimistic-mutation',
    uuid: '00000000-0000-4000-8000-000000000001',
    query: 'mutation SetTaskProperty { setTaskProperty { property { id } } }',
    data: {},
    createdAtMs: 0,
    owner: 'runner',
    nowMs: 0,
    leaseExpiresAtMs: 100,
  };

  it.each([
    undefined,
    { taskId: 'task', change: { kind: 'dependsOn', targetIds: ['blocker'] } },
    { taskId: 'task', change: { kind: 'blocking', targetIds: ['dependent'] } },
    { taskId: 'task', change: { kind: 'status', optionIds: [] } },
    {
      taskId: 'task',
      change: { kind: 'status', optionIds: [], futureField: [] },
    },
  ])(
    'routes optional authored task recipes without changing the enqueue contract',
    (taskDependencyRecipe) => {
      expect(isCacheRequest({ ...request, taskDependencyRecipe })).toBe(true);
    }
  );

  it.each([
    null,
    { taskId: 'task', change: { kind: 'dependsOn', targetIds: [1] } },
    { taskId: 'task', change: { kind: 'unknown', targetIds: [] } },
  ])(
    'rejects malformed task recipes at the coordinator boundary',
    (taskDependencyRecipe) => {
      expect(isCacheRequest({ ...request, taskDependencyRecipe })).toBe(false);
    }
  );
});

it('validates guarded hydration without stripping or weakening its scope', () => {
  const request = {
    id: 1,
    kind: 'hydrate',
    query: '{ user { id } }',
    data: {},
    hydrationScope: {
      identity: 'viewer',
      storageGeneration: '00000000-0000-4000-8000-000000000001',
    },
  };
  expect(isCacheRequest(request)).toBe(true);
  for (const hydrationScope of [
    { identity: 'viewer' },
    { ...request.hydrationScope, storageGeneration: 'bad' },
    { ...request.hydrationScope, identity: '' },
    null,
  ]) {
    expect(isCacheRequest({ ...request, hydrationScope })).toBe(false);
  }
});

const version = {
  coordinatorVersion: CACHE_COORDINATOR_PROTOCOL_VERSION,
} as const;

it.each([undefined, 'DRAFT_ALREADY_SENT', 'INTERNAL', 42, null])(
  'validates optional rollback and settlement domain code %j',
  (errorCode) => {
    const expected = errorCode === undefined || typeof errorCode === 'string';
    expect(
      isCacheRequest({
        id: 1,
        kind: 'rollback-optimistic-write',
        transactionId: '1',
        leaseOwner: 'runner',
        leaseGeneration: '1',
        error: 'rejected',
        errorCode,
      })
    ).toBe(expected);
    expect(
      isCachePush({
        kind: 'mutation-settled',
        settlement: {
          transactionId: '1',
          status: 'permanently-failed',
          error: 'rejected',
          errorCode,
        },
      })
    ).toBe(expected);
  }
);

it.each([undefined, true, false, 'true', 1, null])(
  'validates retry-budget classification %j',
  (serverFailure) => {
    expect(
      isCacheRequest({
        id: 1,
        kind: 'defer-optimistic-write',
        transactionId: '1',
        leaseOwner: 'runner',
        leaseGeneration: '1',
        nextAttemptAtMs: 100,
        error: 'failed',
        serverFailure,
      })
    ).toBe(serverFailure === undefined || typeof serverFailure === 'boolean');
  }
);

const enginePort = {
  postMessage() {},
  close() {},
  start() {},
} as unknown as MessagePort;

describe('coordinator runtime protocol', () => {
  it('accepts a durable-generation read without caller parameters', () => {
    const request = {
      id: 1,
      kind: 'current-storage-generation',
    };
    expect(isCacheRequest(request)).toBe(true);
    expect(isCacheRequest({ ...request, unexpected: true })).toBe(false);
  });
  it('validates the staged startup handshake and rejects the old ungated protocol', () => {
    const progress = {
      ...version,
      kind: 'engine-startup',
      ownerEpoch: 1,
      phase: 'loading-assets',
      databaseAction: 'open-existing',
      timeoutMs: 300_000,
    };
    expect(validateCoordinatorToTabEnvelope(progress).ok).toBe(true);
    expect(
      validateCoordinatorToTabEnvelope({
        ...progress,
        phase: 'opening-database',
      }).ok
    ).toBe(true);
    for (const invalid of [
      { phase: 'unknown' },
      { timeoutMs: 0 },
      { timeoutMs: Infinity },
      { databaseAction: 'forget' },
      { coordinatorVersion: 2 },
    ]) {
      expect(
        validateCoordinatorToTabEnvelope({ ...progress, ...invalid }).ok
      ).toBe(false);
    }
    const prepared = {
      ...version,
      kind: 'engine-assets-ready',
      tabId: 'tab',
      ownerEpoch: 1,
    };
    expect(validateEngineToCoordinatorEnvelope(prepared).ok).toBe(true);
    expect(
      validateEngineToCoordinatorEnvelope({ ...prepared, extra: true }).ok
    ).toBe(false);
    const grant = { ...version, kind: 'open-engine', ownerEpoch: 1 };
    expect(validateCoordinatorToEngineEnvelope(grant).ok).toBe(true);
    expect(
      validateCoordinatorToEngineEnvelope({ ...grant, coordinatorVersion: 2 })
        .ok
    ).toBe(false);
    // Protocol 5 and earlier granted storage right after assets loaded,
    // before the lock.
    expect(
      validateCoordinatorToEngineEnvelope({ ...grant, coordinatorVersion: 5 })
        .ok
    ).toBe(false);
  });

  it('validates owner-lock retries, unavailability, and stale cleanup envelopes', () => {
    const waiting = {
      ...version,
      kind: 'engine-startup',
      ownerEpoch: 1,
      phase: 'awaiting-owner-lock',
      databaseAction: 'open-existing',
      timeoutMs: 15_000,
    };
    expect(validateCoordinatorToTabEnvelope(waiting).ok).toBe(true);
    for (const invalid of [
      { ...waiting, timeoutMs: undefined },
      { ...waiting, phase: 'owner-lock-blocked' },
    ]) {
      expect(validateCoordinatorToTabEnvelope(invalid).ok).toBe(false);
    }
    const acquired = {
      ...version,
      kind: 'owner-lock-acquired',
      tabId: 'tab',
      ownerEpoch: 1,
    };
    const busy = { ...acquired, kind: 'owner-lock-busy' };
    const unavailable = { ...acquired, kind: 'owner-lock-unavailable' };
    for (const valid of [acquired, busy, unavailable]) {
      expect(validateEngineToCoordinatorEnvelope(valid).ok).toBe(true);
    }
    for (const invalid of [
      { ...acquired, tabId: '' },
      { ...acquired, ownerEpoch: 0 },
      { ...acquired, extra: true },
      { ...busy, attempt: 2 },
      { ...unavailable, reason: 'extra' },
    ]) {
      expect(validateEngineToCoordinatorEnvelope(invalid).ok).toBe(false);
    }

    const cacheUnavailable = {
      ...version,
      kind: 'cache-unavailable',
      reason: 'another app version holds the database',
      unavailableReason: 'files-busy',
    };
    const superseded = {
      ...version,
      kind: 'cache-superseded',
      reason: 'a newer version of the app took over the local cache',
    };
    const removeStale = {
      ...version,
      kind: 'remove-stale-databases',
      tabId: 'tab',
      ownerEpoch: 2,
    };
    for (const valid of [
      cacheUnavailable,
      { ...cacheUnavailable, unavailableReason: 'recovery-failed' },
      { ...version, kind: 'pong' },
      superseded,
      removeStale,
    ]) {
      expect(validateCoordinatorToTabEnvelope(valid).ok).toBe(true);
    }
    for (const invalid of [
      { ...cacheUnavailable, reason: '' },
      { ...cacheUnavailable, superseded: true },
      { ...cacheUnavailable, unavailableReason: undefined },
      { ...version, kind: 'pong', extra: true },
      { ...cacheUnavailable, unavailableReason: 'disk on fire' },
      { ...superseded, reason: '' },
      { ...superseded, superseded: true },
      { ...superseded, buildTime: 1 },
      { ...removeStale, ownerEpoch: 0 },
    ]) {
      expect(validateCoordinatorToTabEnvelope(invalid).ok).toBe(false);
    }

    const cleanup = { ...version, kind: 'remove-stale-databases', scope: 's' };
    expect(validatePageToCleanupEnvelope(cleanup).ok).toBe(true);
    expect(validatePageToCleanupEnvelope({ ...cleanup, scope: '' }).ok).toBe(
      false
    );
    const tally = {
      ...version,
      kind: 'stale-databases-removed',
      removed: 1,
      inUse: 0,
      keptWithQueuedMutations: 2,
      failed: false,
    };
    expect(validateCleanupToPageEnvelope(tally).ok).toBe(true);
    for (const invalid of [
      { ...tally, removed: -1 },
      { ...tally, failed: 'no' },
      { ...tally, extra: true },
    ]) {
      expect(validateCleanupToPageEnvelope(invalid).ok).toBe(false);
    }
    expect(
      isCacheResponse({
        id: 3,
        ok: false,
        error: 'owner lock is held elsewhere',
        errorCode: 'owner-lock-unavailable',
      })
    ).toBe(true);
  });

  it('validates bounded reconciliation evidence without changing exact requests', () => {
    const request = {
      filters: {},
      sortMethod: 'UPDATED_AT',
      sortDirection: 'DESC',
      limit: 20,
    };
    const valid = (baseline?: unknown) =>
      isCacheRequest({
        id: 1,
        kind: 'entity-filter',
        request: { ...request, baseline },
      });
    const entry = {
      key: 'GraphqlSoupDocument:one',
      sortTimestamp: '2026-01-01T00:00:00.123456Z',
    };
    expect(valid()).toBe(true);
    expect(valid([])).toBe(true);
    expect(valid([entry])).toBe(true);
    expect(valid(Array(5001).fill(entry))).toBe(false);
    expect(valid([{ ...entry, key: 'not-a-normalized-key' }])).toBe(false);
    expect(valid([{ ...entry, sortTimestamp: 123 }])).toBe(false);
    expect(valid([{ ...entry, unexpected: true }])).toBe(false);
  });

  it('validates live query cursors and requires a reconciled source', () => {
    const liveQuery = {
      id: 'view',
      document: 'fragment Item on GraphqlSoupDocument { id }',
      fragmentName: 'Item',
      since: '1',
    };
    const request = {
      filters: {},
      sortMethod: 'UPDATED_AT',
      sortDirection: 'DESC',
      limit: 20,
      baseline: [],
      liveQuery,
    };
    const valid = (value: unknown) =>
      isCacheRequest({ id: 1, kind: 'entity-filter', request: value });
    expect(valid(request)).toBe(true);
    expect(
      valid({ ...request, liveQuery: { ...liveQuery, release: true } })
    ).toBe(true);
    expect(valid({ ...request, baseline: undefined })).toBe(false);
    expect(
      valid({ ...request, liveQuery: { ...liveQuery, since: '01' } })
    ).toBe(false);
    expect(valid({ ...request, liveQuery: { ...liveQuery, id: '' } })).toBe(
      false
    );
  });

  it("ranks only a filter read that registers nothing with a typed search's rows", () => {
    const request = {
      filters: {},
      sortMethod: 'UPDATED_AT',
      sortDirection: 'DESC',
      limit: 20,
    };
    const valid = (value: unknown, priority: unknown) =>
      isCacheRequest({
        id: 1,
        kind: 'entity-filter',
        request: value,
        priority,
      });
    expect(valid(request, undefined)).toBe(true);
    expect(valid(request, 'typed-search')).toBe(true);
    expect(valid(request, 'user-visible')).toBe(false);
    expect(
      valid(
        {
          ...request,
          baseline: [],
          liveQuery: {
            id: 'view',
            document: 'fragment Item on GraphqlSoupDocument { id }',
            fragmentName: 'Item',
          },
        },
        'typed-search'
      )
    ).toBe(false);
  });

  it('accepts only the row shapes the engine knows', () => {
    const request = {
      filters: {},
      sortMethod: 'UPDATED_AT',
      sortDirection: 'DESC',
      limit: 20,
      baseline: [],
      liveQuery: {
        id: 'view',
        document: 'fragment Item on GraphqlSoupChannel { id }',
        fragmentName: 'Item',
      },
    };
    const valid = (row: unknown) =>
      isCacheRequest({
        id: 1,
        kind: 'entity-filter',
        request: { ...request, liveQuery: { ...request.liveQuery, row } },
      });
    expect(valid('channel-list')).toBe(true);
    expect(valid(undefined)).toBe(true);
    expect(valid('document-list')).toBe(false);
    expect(valid(1)).toBe(false);
  });

  it('validates Mail pages and reads through a position', () => {
    const request = {
      filters: {},
      sortMethod: 'UPDATED_AT',
      sortDirection: 'DESC',
      limit: 20,
    };
    const valid = (value: unknown) =>
      isCacheRequest({ id: 1, kind: 'entity-filter', request: value });
    const mail = (fields: Record<string, unknown>, limit = 20) =>
      valid({ ...request, limit, mail: { view: 'INBOX', ...fields } });
    expect(mail({})).toBe(true);
    expect(mail({ cursor: 'row' })).toBe(true);
    expect(mail({}, 500)).toBe(false);
    // `limit` is the fewest rows of a read through a position.
    expect(mail({ through: 'row' }, 2_000)).toBe(true);
    expect(mail({ through: 'row' }, 5_001)).toBe(false);
    expect(mail({ cursor: 'row', through: 'row' })).toBe(false);
    expect(mail({ through: 'x'.repeat(4097) })).toBe(false);
    expect(mail({ unexpected: true })).toBe(false);
    const baseline = [
      {
        key: 'GraphqlSoupEmailThread:one',
        sortTimestamp: '2026-01-01T00:00:00Z',
      },
    ];
    expect(valid({ ...request, mail: { view: 'INBOX' }, baseline })).toBe(true);
    expect(
      valid({ ...request, mail: { view: 'INBOX', through: 'row' }, baseline })
    ).toBe(true);
    expect(
      valid({ ...request, mail: { view: 'INBOX', cursor: 'row' }, baseline })
    ).toBe(false);
    expect(
      valid({
        ...request,
        mail: { view: 'INBOX' },
        baseline: Array(5001).fill(baseline[0]),
      })
    ).toBe(false);
  });

  it('validates channel timeline page, commit, evict and stats requests', () => {
    const page = { channelId: 'c1', limit: 50 };
    const pageRequest = (request: unknown) =>
      isCacheRequest({ id: 1, kind: 'channel-timeline', request });
    expect(pageRequest(page)).toBe(true);
    expect(pageRequest({ ...page, threadRootId: 'm1', before: 'k1' })).toBe(
      true
    );
    expect(pageRequest({ ...page, around: 'GraphqlChannelMessage:m1' })).toBe(
      true
    );
    expect(pageRequest({ ...page, limit: 0 })).toBe(false);
    expect(pageRequest({ ...page, limit: 101 })).toBe(false);
    expect(pageRequest({ ...page, before: 'k1', after: 'k2' })).toBe(false);
    expect(pageRequest({ ...page, before: 'has space' })).toBe(false);
    expect(pageRequest({ ...page, around: 'm1' })).toBe(false);
    expect(pageRequest({ ...page, channelId: '' })).toBe(false);
    expect(pageRequest({ ...page, extra: true })).toBe(false);

    const commit = {
      channelId: 'c1',
      seq: '5',
      watermark: { kind: 'advance', from: '4' },
      coverage: [
        { start: '', end: '\u{10FFFF}' },
        { threadRootId: 'm1', start: 'k1', end: 'k2' },
      ],
      removedIds: ['m2'],
      droppedThreadRootIds: ['m3'],
      touchedAtMs: 10,
      reset: true,
    };
    const generation = '00000000-0000-4000-8000-000000000001';
    // A commit is checked the same alone and beside the response it describes.
    for (const request of [
      (commit: unknown) => ({ kind: 'channel-timeline-commit', commit }),
      (channelCommit: unknown) => ({ kind: 'write', data: {}, channelCommit }),
      (channelCommit: unknown) => ({
        kind: 'hydrate',
        data: {},
        channelCommit,
      }),
    ]) {
      const accepts = (commit: unknown) =>
        isCacheRequest({
          id: 1,
          generation,
          ...request(commit),
          ...(request(commit).kind === 'channel-timeline-commit'
            ? {}
            : { query: '{ user { id } }' }),
        });
      expect(accepts(commit)).toBe(true);
      expect(accepts({ channelId: 'c1' })).toBe(true);
      expect(accepts({ ...commit, watermark: { kind: 'lower' } })).toBe(true);
      expect(accepts({})).toBe(false);
      expect(accepts({ ...commit, extra: 1 })).toBe(false);
      expect(accepts({ ...commit, seq: '-1' })).toBe(false);
      expect(accepts({ ...commit, watermark: { kind: 'advance' } })).toBe(
        false
      );
      expect(
        accepts({ ...commit, watermark: { kind: 'lower', from: '1' } })
      ).toBe(false);
      expect(accepts({ ...commit, removedIds: [''] })).toBe(false);
      expect(
        accepts({ ...commit, coverage: [{ start: 'a b', end: 'c' }] })
      ).toBe(false);
    }

    const evictRequest = (eviction: unknown) =>
      isCacheRequest({ id: 1, kind: 'channel-timeline-evict', eviction });
    expect(evictRequest({ touchedBeforeMs: 1, maxChannels: 200 })).toBe(true);
    expect(evictRequest({ touchedBeforeMs: 1, maxChannels: 201 })).toBe(false);
    expect(evictRequest({ touchedBeforeMs: 1.5, maxChannels: 1 })).toBe(false);

    expect(isCacheRequest({ id: 1, kind: 'channel-timeline-stats' })).toBe(
      true
    );
    expect(
      isCacheRequest({ id: 1, kind: 'channel-timeline-stats', extra: 1 })
    ).toBe(false);
  });

  it('validates streamed sync requests', () => {
    const args = {
      url: 'https://api.example.test/items/soup/graphql/stream',
      headers: { 'x-macro-mail-cache-profile': 'v2' },
      pass: 'second',
      maxPages: 20,
      calendar: { timeZone: 'Europe/Berlin' },
      completedSince: '2026-11-01T00:00:00.000Z',
      skipLanes: ['email-older'],
      queries: { SoupBackfill: 'query SoupBackfill { user { id } }' },
    };
    const valid = (value: unknown) =>
      isCacheRequest({ id: 1, kind: 'sync-start', args: value });
    expect(valid(args)).toBe(true);
    expect(
      valid({
        url: args.url,
        headers: {},
        pass: 'first',
        maxPages: 0,
        queries: {},
      })
    ).toBe(true);
    expect(isCacheRequest({ id: 1, kind: 'sync-stop' })).toBe(true);
    expect(isCacheRequest({ id: 1, kind: 'sync-stop', run: 4 })).toBe(true);
    expect(isCacheRequest({ id: 1, kind: 'sync-stop', run: 0 })).toBe(false);
    expect(isCacheRequest({ id: 1, kind: 'sync-state' })).toBe(false);
    expect(isCacheRequest({ id: 1, kind: 'sync-lanes' })).toBe(true);
    expect(isCacheRequest({ id: 1, kind: 'sync-lanes', pass: 'first' })).toBe(
      false
    );
    for (const invalid of [
      { ...args, url: 5 },
      { ...args, headers: { bad: 1 } },
      { ...args, pass: undefined },
      { ...args, pass: 'third' },
      { ...args, maxPages: 1.5 },
      { ...args, extra: true },
      { ...args, lanes: [] },
      { ...args, calendar: { timeZone: 'UTC', coverage: [] } },
      { ...args, completedSince: 5 },
      { ...args, skipLanes: [1] },
      { ...args, queries: undefined },
      { ...args, queries: { SoupBackfill: 1 } },
      { ...args, client: { session: 's', stream: 0, platform: 'phone' } },
    ]) {
      expect(valid(invalid)).toBe(false);
    }
  });

  it('validates calendar range, commit, and uncertain-event requests', () => {
    const range = { startMs: 0, endMs: 10, startDay: 0, endDay: 1 };
    const rangeRequest = (request: unknown) =>
      isCacheRequest({ id: 1, kind: 'calendar-range', request });
    expect(rangeRequest(range)).toBe(true);
    expect(
      rangeRequest({ ...range, eventKey: 'GraphqlCalendarEvent:e1' })
    ).toBe(true);
    expect(rangeRequest({ ...range, endMs: -1 })).toBe(false);
    expect(rangeRequest({ ...range, startDay: 0.5 })).toBe(false);
    expect(rangeRequest({ ...range, eventKey: 'e1' })).toBe(false);
    expect(rangeRequest({ ...range, extra: true })).toBe(false);

    const commitRequest = (commit: unknown) =>
      isCacheRequest({ id: 1, kind: 'calendar-commit', commit });
    expect(commitRequest({})).toBe(true);
    expect(
      commitRequest({
        coverage: [{ kind: 'allDay', start: 0, end: 7 }],
        replacedEvents: [
          {
            eventKey: 'GraphqlCalendarEvent:e1',
            occurrenceKeys: ['GraphqlCalendarOccurrence:e1:k'],
          },
        ],
        deletedEventKeys: ['GraphqlCalendarEvent:e2'],
        deletedCalendarKeys: ['GraphqlCalendar:c1'],
        removedLinkIds: ['l2'],
        watermark: {
          kind: 'advance',
          since: [{ linkId: 'l1', seq: '1' }],
          to: [{ linkId: 'l1', seq: '9' }],
        },
        freshness: 'fresh',
        reset: false,
      })
    ).toBe(true);
    for (const invalid of [
      { coverage: [{ kind: 'week', start: 0, end: 1 }] },
      { deletedEventKeys: ['e2'] },
      { removedLinkIds: [''] },
      { watermark: { kind: 'merge', links: [{ linkId: 'l1', seq: 1 }] } },
      { watermark: { kind: 'merge', links: [{ linkId: 'l1', seq: '-1' }] } },
      { watermark: { kind: 'replace', links: [] } },
      { freshness: 'unknown' },
      { reset: 'yes' },
      { extra: true },
    ]) {
      expect(commitRequest(invalid)).toBe(false);
    }

    const enqueue = (uncertainCalendarEventKeys: unknown) =>
      isCacheRequest({
        id: 1,
        kind: 'enqueue-optimistic-mutation',
        uuid: '00000000-0000-4000-8000-000000000001',
        query: 'mutation M { m }',
        data: {},
        uncertainCalendarEventKeys,
        createdAtMs: 0,
        owner: 'runner',
        nowMs: 0,
        leaseExpiresAtMs: 1,
      });
    expect(enqueue(undefined)).toBe(true);
    expect(enqueue(['GraphqlCalendarEvent:e1'])).toBe(true);
    expect(enqueue(['e1'])).toBe(false);
    expect(enqueue(Array(257).fill('GraphqlCalendarEvent:e1'))).toBe(false);
  });

  it('validates cache RPCs and rejects unknown fields or kinds', () => {
    expect(isCacheRequest({ id: 0, kind: 'clear' })).toBe(true);
    expect(isCacheRequest({ id: 1, kind: 'current-revision' })).toBe(true);
    expect(isCacheRequest({ id: 1, kind: 'read', query: '{ x }' })).toBe(true);
    expect(
      isCacheRequest({
        id: 2,
        kind: 'write',
        originOpId: 'client:1',
        registration: {
          opId: 'client:1',
          entityResolvers: [
            {
              parentType: 'GraphqlUser',
              fieldName: 'emailThread',
              targetType: 'GraphqlSoupEmailThread',
              argumentPath: ['input', 'threadId'],
            },
          ],
        },
        query: '{ user { id } }',
        data: { user: { id: 'user-1' } },
      })
    ).toBe(true);
    expect(
      isCacheRequest({
        id: 2,
        kind: 'write',
        registration: { opId: '', entityResolvers: [] },
        query: '{ user { id } }',
        data: { user: { id: 'user-1' } },
      })
    ).toBe(false);
    const enqueue = {
      id: 2,
      kind: 'enqueue-optimistic-mutation',
      uuid: '00000000-0000-4000-8000-000000000001',
      query: 'mutation Update { update }',
      data: { update: true },
      createdAtMs: 1,
      owner: 'runner',
      nowMs: 1,
      leaseExpiresAtMs: 1_001,
    };
    expect(isCacheRequest(enqueue)).toBe(true);
    expect(isCacheRequest({ ...enqueue, uuid: undefined })).toBe(false);
    expect(
      isCacheRequest({
        id: 2,
        kind: 'read-records-by-keys',
        document: 'fragment Item on GraphqlSoupDocument { name }',
        fragmentName: 'Item',
        keys: ['GraphqlSoupDocument:one'],
      })
    ).toBe(true);
    expect(
      isCacheRequest({
        id: 2,
        kind: 'search',
        request: {
          profile: 'quick-access-v1',
          buckets: ['document'],
          query: 'plan',
          limit: 20,
          nowMs: 123,
        },
      })
    ).toBe(true);
    expect(
      isCacheRequest({
        id: 2,
        kind: 'search',
        request: {
          profile: 'quick-access-v1',
          buckets: ['document'],
          query: 'plan',
          limit: 20,
          nowMs: 123,
          extra: true,
        },
      })
    ).toBe(false);
    expect(isCacheRequest({ id: 1, kind: 'clear', surprise: true })).toBe(
      false
    );
    expect(isCacheRequest({ id: 1, kind: 'future-kind' })).toBe(false);
    expect(isCacheResponse({ id: 3, ok: true, result: undefined })).toBe(true);
    expect(isCacheResponse({ id: 3, ok: false, error: 'failed' })).toBe(true);
    expect(
      isCacheResponse({
        id: 3,
        ok: false,
        error: 'failed',
        errorCode: 'owner-epoch-lost',
      })
    ).toBe(true);
    expect(
      isCacheResponse({
        id: 3,
        ok: false,
        error: 'failed',
        errorCode: 'future-code',
      })
    ).toBe(false);
    expect(isCacheResponse({ id: 3, ok: false, error: 4 })).toBe(false);
    expect(
      isCachePush({
        kind: 'cache-changed',
        revision: INITIAL_CACHE_REVISION,
      })
    ).toBe(true);
    expect(
      isCachePush({
        kind: 'mutation-settled',
        settlement: { transactionId: '1', status: 'committed' },
      })
    ).toBe(true);
  });

  it('enforces search and record-key bounds at coordinator ingress', () => {
    const validSearch = {
      profile: 'quick-access-v1',
      buckets: ['document'],
      query: 'plan',
      limit: 20,
      nowMs: 123,
    };
    const acceptsSearch = (request: Record<string, unknown>) =>
      isCacheRequest({ id: 2, kind: 'search', request });

    expect(acceptsSearch({ ...validSearch, limit: 501 })).toBe(false);
    expect(acceptsSearch({ ...validSearch, query: 'é'.repeat(257) })).toBe(
      false
    );
    expect(acceptsSearch({ ...validSearch, buckets: ['Invalid'] })).toBe(false);
    expect(acceptsSearch({ ...validSearch, nowMs: -1 })).toBe(false);
    expect(
      acceptsSearch({
        ...validSearch,
        cursor: { timestampMs: 1, recordKey: 'ROOT_QUERY' },
      })
    ).toBe(false);

    const selectionRequest = (keys: string[], priority?: string) =>
      isCacheRequest({
        id: 2,
        kind: 'read-records-by-keys',
        document: 'fragment Item on GraphqlSoupDocument { name }',
        fragmentName: 'Item',
        keys,
        ...(priority ? { priority } : {}),
      });
    expect(selectionRequest(['GraphqlSoupDocument:one'], 'typed-search')).toBe(
      true
    );
    expect(selectionRequest(['GraphqlSoupDocument:one'], 'user-visible')).toBe(
      false
    );
    expect(selectionRequest(['ROOT_QUERY'])).toBe(false);
    expect(selectionRequest([`Thing:${'x'.repeat(1024)}`])).toBe(false);
  });

  it.each([
    {
      ...version,
      kind: 'register-tab',
      scope: 'scope',
      tabId: 'tab',
      livenessLockName: 'graphql-cache-tab:scope:tab',
      visible: true,
      buildTime: 1_790_000_000_000,
    },
    {
      ...version,
      kind: 'register-tab',
      scope: 'scope',
      tabId: 'tab',
      livenessLockName: 'graphql-cache-tab:scope:tab',
      visible: true,
      buildTime: 1_790_000_000_000,
      generation: 1_790_000_100_000,
    },
    {
      ...version,
      kind: 'cache-request',
      tabId: 'tab',
      request: { id: 1, kind: 'clear' },
    },
    {
      ...version,
      kind: 'attach-engine-port',
      tabId: 'tab',
      ownerEpoch: 1,
      enginePort,
    },
    {
      ...version,
      kind: 'graceful-departure',
      tabId: 'tab',
      ownerEpoch: 1,
    },
    {
      ...version,
      kind: 'navigation-departure',
      tabId: 'tab',
      ownerEpoch: 1,
      reason: 'pagehide',
    },
    {
      ...version,
      kind: 'engine-lost',
      tabId: 'tab',
      ownerEpoch: 1,
      reason: 'failed',
    },
    {
      ...version,
      kind: 'disconnect-tab',
      tabId: 'tab',
      reason: 'closed',
    },
  ])('accepts tab envelope $kind', (message) => {
    expect(validateTabToCoordinatorEnvelope(message)).toEqual({
      ok: true,
      value: message,
    });
  });

  it.each([
    { ...version, kind: 'registered', tabId: 'tab' },
    { ...version, kind: 'registered', tabId: 'tab', ownerElsewhere: true },
    { ...version, kind: 'registered', tabId: 'tab', coordinatorLockName: 'a' },
    {
      ...version,
      kind: 'become-owner',
      scope: 'scope',
      tabId: 'tab',
      ownerEpoch: 1,
      databaseAction: 'open-existing',
      ownerLockName: 'owner-lock',
    },
    {
      ...version,
      kind: 'cache-message',
      message: { id: 1, ok: true, result: null },
    },
    {
      ...version,
      kind: 'terminate-engine',
      tabId: 'tab',
      ownerEpoch: 1,
      reason: 'failed',
    },
    {
      ...version,
      kind: 'retire-complete',
      tabId: 'tab',
      ownerEpoch: 1,
    },
    {
      ...version,
      kind: 'engine-replaced',
      ownerEpoch: 2,
      openOutcome: 'opened-existing',
      queue: 'preserved',
    },
    { ...version, kind: 'protocol-error', error: 'bad envelope' },
    { ...version, kind: 'connection-closed', reason: 'tab messageerror' },
  ])('accepts coordinator-to-tab envelope $kind', (message) => {
    expect(validateCoordinatorToTabEnvelope(message).ok).toBe(true);
  });

  it.each([false, 'yes', null])(
    'rejects a registration whose ownerElsewhere is %s',
    (ownerElsewhere) => {
      expect(
        validateCoordinatorToTabEnvelope({
          ...version,
          kind: 'registered',
          tabId: 'tab',
          ownerElsewhere,
        }).ok
      ).toBe(false);
    }
  );

  it.each(['', 1, null])(
    'rejects a registration whose coordinatorLockName is %s',
    (coordinatorLockName) => {
      expect(
        validateCoordinatorToTabEnvelope({
          ...version,
          kind: 'registered',
          tabId: 'tab',
          coordinatorLockName,
        }).ok
      ).toBe(false);
    }
  );

  it.each([
    'opened-existing',
    'opened-new',
    'reset-incompatible',
    'reset-corrupt',
    'reset-storage-uncertain',
  ])(
    'retains the validated storage outcome %s on replacement',
    (openOutcome) => {
      const message = {
        ...version,
        kind: 'engine-replaced',
        ownerEpoch: 2,
        openOutcome,
        queue: openOutcome === 'opened-existing' ? 'preserved' : 'reset',
      };
      expect(validateCoordinatorToTabEnvelope(message)).toEqual({
        ok: true,
        value: message,
      });
    }
  );

  it.each([undefined, null, true, 'kept'])(
    'rejects an engine whose queue state is %s',
    (queue) => {
      expect(
        validateCoordinatorToTabEnvelope({
          ...version,
          kind: 'engine-replaced',
          ownerEpoch: 2,
          openOutcome: 'reset-storage-uncertain',
          queue,
        }).ok
      ).toBe(false);
      expect(
        validateEngineToCoordinatorEnvelope({
          ...version,
          kind: 'engine-ready',
          tabId: 'tab',
          ownerEpoch: 1,
          ownerLockName: 'owner-lock',
          ownerLockHeld: true,
          databaseActionProof: 'wiped-before-open',
          openOutcome: 'reset-storage-uncertain',
          queue,
        }).ok
      ).toBe(false);
    }
  );

  it.each([undefined, null, 'open-existing', 'unknown'])(
    'rejects ambiguous replacement storage outcome %s',
    (openOutcome) => {
      expect(
        validateCoordinatorToTabEnvelope({
          ...version,
          kind: 'engine-replaced',
          ownerEpoch: 2,
          openOutcome,
        }).ok
      ).toBe(false);
    }
  );

  it('rejects the old protocol rather than guessing whether storage survived', () => {
    expect(
      validateCoordinatorToTabEnvelope({
        coordinatorVersion: 3,
        kind: 'engine-replaced',
        ownerEpoch: 2,
      }).ok
    ).toBe(false);
  });

  it('validates activation and both direct-port directions', () => {
    expect(
      validatePageToEngineEnvelope({
        ...version,
        kind: 'activate-engine',
        scope: 'scope',
        tabId: 'tab',
        ownerEpoch: 1,
        databaseAction: 'wipe-before-open',
        ownerLockName: 'owner-lock',
      }).ok
    ).toBe(true);
    expect(
      validateCoordinatorToEngineEnvelope({
        ...version,
        kind: 'engine-request',
        ownerEpoch: 1,
        routeId: 7,
        request: { id: 7, kind: 'clear' },
      }).ok
    ).toBe(true);
    expect(
      validateCoordinatorToEngineEnvelope({
        ...version,
        kind: 'engine-request',
        ownerEpoch: 1,
        routeId: 7,
        request: { id: 6, kind: 'clear' },
      }).ok
    ).toBe(false);
    expect(
      validateEngineToCoordinatorEnvelope({
        ...version,
        kind: 'engine-ready',
        tabId: 'tab',
        ownerEpoch: 1,
        ownerLockName: 'owner-lock',
        ownerLockHeld: true,
        databaseActionProof: 'wiped-before-open',
        openOutcome: 'reset-storage-uncertain',
        queue: 'preserved',
      }).ok
    ).toBe(true);
    for (const [ownerLockClientId, ok] of [
      ['client', true],
      [undefined, true],
      ['', false],
      [1, false],
    ] as const) {
      expect(
        validateEngineToCoordinatorEnvelope({
          ...version,
          kind: 'engine-ready',
          tabId: 'tab',
          ownerEpoch: 1,
          ownerLockName: 'owner-lock',
          ownerLockHeld: true,
          ownerLockClientId,
          databaseActionProof: 'opened-existing',
          openOutcome: 'opened-existing',
          queue: 'preserved',
        }).ok
      ).toBe(ok);
    }
    expect(
      validateEngineToCoordinatorEnvelope({
        ...version,
        kind: 'engine-ready',
        tabId: 'tab',
        ownerEpoch: 1,
        ownerLockName: 'owner-lock',
        ownerLockHeld: false,
        databaseActionProof: 'wiped-before-open',
        openOutcome: 'reset-storage-uncertain',
        queue: 'preserved',
      }).ok
    ).toBe(false);
    expect(
      validateEngineToCoordinatorEnvelope({
        ...version,
        kind: 'engine-fatal',
        tabId: 'tab',
        ownerEpoch: 1,
        reason: 'reset',
        fatalCode: 'storage-reset-required',
      }).ok
    ).toBe(true);
    expect(
      validateEngineToCoordinatorEnvelope({
        ...version,
        kind: 'activation-failed',
        tabId: 'tab',
        ownerEpoch: 1,
        reason: 'open failed',
        failureCode: 'recovery-open-failed',
      }).ok
    ).toBe(true);
    expect(
      validateEngineToCoordinatorEnvelope({
        ...version,
        kind: 'activation-failed',
        tabId: 'tab',
        ownerEpoch: 1,
        reason: 'OPFS sync handle open failed (NoModificationAllowedError)',
        failureCode: 'storage-busy',
      }).ok
    ).toBe(true);
    expect(
      validateEngineToCoordinatorEnvelope({
        ...version,
        kind: 'activation-failed',
        tabId: 'tab',
        ownerEpoch: 1,
        reason: 'open failed',
        failureCode: 'busy',
      }).ok
    ).toBe(false);
    expect(
      validateEngineToCoordinatorEnvelope({
        ...version,
        kind: 'engine-response',
        ownerEpoch: 1,
        routeId: 7,
        response: {
          id: 7,
          ok: false,
          error: 'forged topology loss',
          errorCode: 'owner-epoch-lost',
        },
      }).ok
    ).toBe(false);
  });

  it('rejects missing versions, non-positive epochs, extra fields, and malformed nested payloads', () => {
    expect(
      validateTabToCoordinatorEnvelope({
        kind: 'register-tab',
        scope: 'scope',
        tabId: 'tab',
        livenessLockName: 'lock',
        visible: true,
        buildTime: 0,
      }).ok
    ).toBe(false);
    expect(
      validateTabToCoordinatorEnvelope({
        ...version,
        kind: 'register-tab',
        scope: 'scope',
        tabId: 'tab',
        livenessLockName: 'lock',
        visible: true,
        buildTime: 0,
        generation: -1,
      }).ok
    ).toBe(false);
    // Every page reports its build, which decides database takeovers.
    expect(
      validateTabToCoordinatorEnvelope({
        ...version,
        kind: 'register-tab',
        scope: 'scope',
        tabId: 'tab',
        livenessLockName: 'lock',
        visible: true,
      }).ok
    ).toBe(false);
    expect(
      validateCoordinatorToTabEnvelope({
        ...version,
        kind: 'engine-replaced',
        ownerEpoch: 0,
      }).ok
    ).toBe(false);
    expect(
      validateCoordinatorToTabEnvelope({
        coordinatorVersion: CACHE_COORDINATOR_PROTOCOL_VERSION + 1,
        kind: 'engine-replaced',
        ownerEpoch: 1,
      }).ok
    ).toBe(false);
    expect(
      validateEngineToCoordinatorEnvelope({
        ...version,
        kind: 'heartbeat-ack',
        ownerEpoch: 1,
        heartbeatId: 1,
        extra: true,
      }).ok
    ).toBe(false);
    expect(
      validateCoordinatorToEngineEnvelope({
        ...version,
        kind: 'engine-request',
        ownerEpoch: 1,
        routeId: 1,
        request: { id: 1, kind: 'unknown' },
      }).ok
    ).toBe(false);
  });

  it('derives the exact UTF-8 canonical turso-opfs lock name', () => {
    // The current versions moved past the unversioned name, so the lock
    // names the versioned database that builds before them never held.
    expect(databaseOwnerLockName('scope')).toBe(
      'macro:turso-opfs:v1:29:graphql-cache:scope:s4.v4.t15'
    );
    expect(databaseOwnerLockName('é')).toBe(
      'macro:turso-opfs:v1:26:graphql-cache:é:s4.v4.t15'
    );
  });

  it('mirrors the storage versions the Rust crates embed in database names', () => {
    const repositoryRoot = resolve(
      dirname(fileURLToPath(import.meta.url)),
      '../../../../../..'
    );
    const rustSource = (path: string): string =>
      readFileSync(resolve(repositoryRoot, path), 'utf8');
    const rustConstant = (path: string, name: string): number => {
      const found = new RegExp(`pub const ${name}: u32 = (\\d+);`).exec(
        rustSource(path)
      );
      if (!found?.[1]) throw new Error(`${name} not found in ${path}`);
      return Number(found[1]);
    };
    const unversioned =
      /pub const UNVERSIONED_STORAGE_VERSIONS: \(u32, u32, u32\) = \((\d+), (\d+), (\d+)\);/.exec(
        rustSource('crates/local_cache/cache_core/src/codec.rs')
      );
    if (!unversioned) throw new Error('UNVERSIONED_STORAGE_VERSIONS not found');
    expect(UNVERSIONED_STORAGE_VERSION).toEqual({
      schemaCompatibilityEpoch: Number(unversioned[1]),
      formatVersion: Number(unversioned[2]),
      storageSchemaVersion: Number(unversioned[3]),
    });
    expect(CACHE_STORAGE_VERSION).toEqual({
      schemaCompatibilityEpoch: rustConstant(
        'crates/local_cache/cache_schema/src/lib.rs',
        'CACHE_SCHEMA_COMPATIBILITY_EPOCH'
      ),
      formatVersion: rustConstant(
        'crates/local_cache/cache_core/src/codec.rs',
        'CACHE_FORMAT_VERSION'
      ),
      storageSchemaVersion: rustConstant(
        'crates/local_cache/cache_turso/src/storage.rs',
        'STORAGE_SCHEMA_VERSION'
      ),
    });
  });

  it("recognizes only this scope's older databases as stale", () => {
    const { schemaCompatibilityEpoch, formatVersion, storageSchemaVersion } =
      CACHE_STORAGE_VERSION;
    const own = cacheDatabaseIdentity('a');
    const versioned = (storage: number): string =>
      `graphql-cache:a:s${schemaCompatibilityEpoch}.v${formatVersion}.t${storage}`;
    // The current versions moved past the unversioned name.
    expect(own).toBe(versioned(storageSchemaVersion));
    expect(isStaleCacheDatabaseIdentity('a', own)).toBe(false);
    expect(isStaleCacheDatabaseIdentity('a', 'graphql-cache:a')).toBe(true);
    expect(isStaleCacheDatabaseIdentity('a', 'graphql-cache:a:s1.v2.t3')).toBe(
      true
    );
    expect(
      isStaleCacheDatabaseIdentity('a', versioned(storageSchemaVersion - 1))
    ).toBe(true);
    for (const other of [
      // A newer build may come back after a rollback, so it keeps its file.
      versioned(storageSchemaVersion + 1),
      'graphql-cache:a:s99.v0.t0',
      'graphql-cache:b:s1.v2.t3',
      'graphql-cache:ab',
      'graphql-cache:a-wal',
      'graphql-cache:a:s1.v2',
      'graphql-cache:a:s1.v2.t3.x',
      'graphql-cache:quarantine:a',
    ]) {
      expect(isStaleCacheDatabaseIdentity('a', other)).toBe(false);
    }
    expect(
      tabIdFromLivenessLockName('a', tabLivenessLockName('a', 'tab-1'))
    ).toBe('tab-1');
    expect(
      tabIdFromLivenessLockName('a', tabLivenessLockName('ab', 'tab-1'))
    ).toBeUndefined();
    expect(
      tabIdFromLivenessLockName('a', 'graphql-cache-tab:a:')
    ).toBeUndefined();
  });
});
