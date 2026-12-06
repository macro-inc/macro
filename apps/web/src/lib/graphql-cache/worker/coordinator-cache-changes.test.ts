import { expect, it } from 'vitest';
import {
  type CachePush,
  type CacheRequest,
  parseCacheRevision,
} from '../protocol';
import { CoordinatorCore } from './coordinator-core';
import type { EngineOpenOutcome } from './coordinator-protocol';

function ready(
  core: CoordinatorCore,
  tabId: string,
  ownerEpoch: number,
  openOutcome: EngineOpenOutcome = 'opened-existing'
) {
  core.beginOwnerLockWait(tabId, ownerEpoch);
  core.beginEngineOpen(tabId, ownerEpoch);
  return core.engineReady({
    tabId,
    ownerEpoch,
    ownerLockName: 'lock',
    expectedOwnerLockName: 'lock',
    ownerLockHeld: true,
    databaseActionProof: openOutcome.startsWith('reset-')
      ? 'wiped-before-open'
      : 'opened-existing',
    openOutcome,
    queue: openOutcome === 'opened-existing' ? 'preserved' : 'reset',
  });
}

function resume(requests: CacheRequest[]) {
  const core = new CoordinatorCore('synthetic');
  core.registerTab('a');
  ready(core, 'a', 1);
  core.setTabVisibility('a', false);
  core.drainHiddenOwner(1);
  core.engineDrained('a', 1);
  expect(core.state.kind).toBe('parked');
  for (const request of requests)
    expect(core.request('a', request)).toEqual([]);
  core.setTabVisibility('a', true);
  const routes = ready(core, 'a', 2).filter(
    (action) => action.kind === 'route-request'
  );
  expect(routes).toHaveLength(requests.length);
  return {
    core,
    routes,
    push: (push: CachePush) => core.enginePush(2, push),
    reply: (index: number, ok = true) => {
      const route = routes[index];
      if (!route) throw new Error('missing route');
      return core.engineResponse(
        2,
        route.routeId,
        ok
          ? { id: route.routeId, ok: true, result: null }
          : { id: route.routeId, ok: false, error: 'write rejected' }
      );
    },
  };
}

it('announces the full resume backlog once, even when the engine executes each port message separately', () => {
  const names = [
    'SoupUpdates',
    'ChannelUnreadPresence',
    'CalendarChanges',
    'Calendars',
  ];
  const { push, reply } = resume([
    ...names.map(
      (operationName, index): CacheRequest => ({
        id: index + 1,
        kind: 'write',
        query: `query ${operationName} { value }`,
        data: { value: index },
      })
    ),
    { id: 5, kind: 'calendar-commit', commit: { freshness: 'fresh' } },
  ]);
  for (let index = 0; index < names.length; index += 1) {
    expect(
      push({
        kind: 'cache-changed',
        revision: parseCacheRevision(String(index + 1)),
        searchChangedBuckets: index === 0 ? ['note'] : ['calendar'],
      })
    ).toEqual([]);
    expect(reply(index)).toEqual([
      {
        kind: 'deliver-response',
        tabId: 'a',
        response: { id: index + 1, ok: true, result: null },
      },
    ]);
  }
  expect(
    push({
      kind: 'cache-changed',
      revision: parseCacheRevision('5'),
      searchChangedBuckets: [],
    })
  ).toEqual([
    {
      kind: 'broadcast-push',
      push: {
        kind: 'cache-changed',
        revision: '5',
        searchChangedBuckets: ['note', 'calendar'],
      },
      coalescedCount: 5,
    },
  ]);
  expect(reply(4)).toHaveLength(1);
});

it.each([true, false])(
  'flushes committed hints when the last request has no push (success: %s)',
  (ok) => {
    const { push, reply } = resume([
      { id: 1, kind: 'write', query: '{ value }', data: { value: 1 } },
      { id: 2, kind: 'read', query: '{ value }' },
    ]);
    expect(
      push({ kind: 'cache-changed', revision: parseCacheRevision('1') })
    ).toEqual([]);
    reply(0);
    expect(reply(1, ok)).toEqual([
      {
        kind: 'broadcast-push',
        push: { kind: 'cache-changed', revision: '1' },
      },
      {
        kind: 'deliver-response',
        tabId: 'a',
        response: ok
          ? { id: 2, ok: true, result: null }
          : { id: 2, ok: false, error: 'write rejected' },
      },
    ]);
  }
);

it('never delays dependency pushes or mutation settlements behind broad refreshes', () => {
  const { push } = resume([
    { id: 1, kind: 'write', query: '{ value }', data: { value: 1 } },
    { id: 2, kind: 'read', query: '{ value }' },
  ]);
  expect(
    push({ kind: 'cache-changed', revision: parseCacheRevision('1') })
  ).toEqual([]);
  const affected: CachePush = {
    kind: 'ops-affected',
    opIds: ['a:1'],
    keys: ['Record:1'],
  };
  const settled: CachePush = {
    kind: 'mutation-settled',
    settlement: {
      transactionId: '1',
      mutationUuid: 'synthetic',
      status: 'committed',
    },
  };
  expect(push(affected)).toEqual([{ kind: 'broadcast-push', push: affected }]);
  expect(push(settled)).toEqual([{ kind: 'broadcast-push', push: settled }]);
});

it('fences a reset immediately and never replays pre-reset revisions or scopes', () => {
  const { push, reply } = resume([
    { id: 1, kind: 'write', query: '{ value }', data: { value: 1 } },
    { id: 2, kind: 'clear' },
    { id: 3, kind: 'write', query: '{ value }', data: { value: 2 } },
  ]);
  push({
    kind: 'cache-changed',
    revision: parseCacheRevision('7'),
    searchChangedBuckets: ['note'],
  });
  reply(0);
  expect(
    push({
      kind: 'cache-changed',
      revision: parseCacheRevision('0'),
      reset: true,
    })
  ).toEqual([
    {
      kind: 'broadcast-push',
      push: { kind: 'cache-changed', revision: '0', reset: true },
    },
  ]);
  reply(1);
  expect(
    push({
      kind: 'cache-changed',
      revision: parseCacheRevision('1'),
      searchChangedBuckets: [],
    })
  ).toEqual([
    {
      kind: 'broadcast-push',
      push: { kind: 'cache-changed', revision: '1', searchChangedBuckets: [] },
    },
  ]);
  expect(reply(2)).toHaveLength(1);
});

it.each([
  { buckets: undefined, expected: undefined },
  { buckets: [], expected: ['note'] },
  { buckets: ['calendar', 'note'], expected: ['note', 'calendar'] },
])(
  'unions authoritative scopes without promoting hydration: $buckets',
  ({ buckets, expected }) => {
    const { push, reply } = resume([
      { id: 1, kind: 'write', query: '{ value }', data: { value: 1 } },
      { id: 2, kind: 'hydrate', query: '{ value }', data: { value: 2 } },
      { id: 3, kind: 'write', query: '{ value }', data: { value: 3 } },
    ]);
    push({
      kind: 'cache-changed',
      revision: parseCacheRevision('1'),
      searchChangedBuckets: ['note'],
    });
    reply(0);
    push({
      kind: 'cache-hydrated',
      revision: parseCacheRevision('2'),
      searchChangedBuckets: ['task'],
    });
    reply(1);
    expect(
      push({
        kind: 'cache-changed',
        revision: parseCacheRevision('3'),
        ...(buckets === undefined ? {} : { searchChangedBuckets: buckets }),
      })
    ).toEqual([
      {
        kind: 'broadcast-push',
        push: {
          kind: 'cache-hydrated',
          revision: '2',
          searchChangedBuckets: ['task'],
        },
      },
      {
        kind: 'broadcast-push',
        push: {
          kind: 'cache-changed',
          revision: '3',
          ...(expected === undefined ? {} : { searchChangedBuckets: expected }),
        },
        coalescedCount: 2,
      },
    ]);
  }
);

it('bounds refresh suppression while more requests remain in flight', () => {
  const { push, reply } = resume(
    Array.from({ length: 65 }, (_, index) => ({
      id: index + 1,
      kind: 'write',
      query: '{ value }',
      data: { value: index },
    }))
  );
  for (let index = 0; index < 64; index += 1) {
    expect(
      push({
        kind: 'cache-changed',
        revision: parseCacheRevision(String(index + 1)),
      })
    ).toEqual([]);
    const actions = reply(index);
    if (index < 63) expect(actions).toHaveLength(1);
    else
      expect(actions[0]).toEqual({
        kind: 'broadcast-push',
        push: { kind: 'cache-changed', revision: '64' },
        coalescedCount: 64,
      });
  }
  expect(
    push({ kind: 'cache-changed', revision: parseCacheRevision('65') })
  ).toEqual([
    { kind: 'broadcast-push', push: { kind: 'cache-changed', revision: '65' } },
  ]);
});

it('flushes accepted changes on owner loss and keeps the new epoch separate', () => {
  const { core, push } = resume([
    { id: 1, kind: 'write', query: '{ value }', data: { value: 1 } },
    { id: 2, kind: 'read', query: '{ value }' },
  ]);
  push({
    kind: 'cache-changed',
    revision: parseCacheRevision('7'),
    searchChangedBuckets: ['note'],
  });
  expect(core.ownerLost('a', 2, 'synthetic loss')[0]).toEqual({
    kind: 'broadcast-push',
    push: {
      kind: 'cache-changed',
      revision: '7',
      searchChangedBuckets: ['note'],
    },
  });
  core.resumeAfterLoss();
  ready(core, 'a', 3, 'reset-storage-uncertain');
  expect(
    core.enginePush(2, {
      kind: 'cache-changed',
      revision: parseCacheRevision('8'),
    })[0]
  ).toMatchObject({ kind: 'drop-stale-engine-message' });
  expect(
    core.enginePush(3, {
      kind: 'cache-changed',
      revision: parseCacheRevision('1'),
      searchChangedBuckets: [],
    })
  ).toEqual([
    {
      kind: 'broadcast-push',
      push: { kind: 'cache-changed', revision: '1', searchChangedBuckets: [] },
    },
  ]);
});

it('flushes when the last waiting caller leaves without waiting for its discarded reply', () => {
  const { core, push } = resume([]);
  core.registerTab('b');
  core.request('b', { id: 1, kind: 'read', query: '{ value }' });
  core.request('b', { id: 2, kind: 'read', query: '{ value }' });
  expect(
    push({ kind: 'cache-changed', revision: parseCacheRevision('1') })
  ).toEqual([]);
  expect(core.tabLost('b')).toContainEqual({
    kind: 'broadcast-push',
    push: { kind: 'cache-changed', revision: '1' },
  });
  expect(core.snapshot().inFlightRequestCount).toBe(0);
});

it('stops the sync run of a tab that is lost', () => {
  const { core, routes } = resume([]);
  core.registerTab('b');
  const start = core
    .request('b', {
      id: 7,
      kind: 'sync-start',
      args: {
        url: 'https://dss.example/items/soup/graphql/stream',
        headers: {},
        pass: 'first',
        queries: {},
      },
    })
    .find((action) => action.kind === 'route-request');
  if (start?.kind !== 'route-request') throw new Error('no start routed');
  expect(routes).toEqual([]);
  const stop = core
    .tabLost('b')
    .find((action) => action.kind === 'route-request');
  // It names the lost tab's run, so it cannot stop a run started since.
  expect(stop).toMatchObject({
    kind: 'route-request',
    ownerTabId: 'a',
    request: { kind: 'sync-stop', run: start.routeId },
  });
  if (stop?.kind !== 'route-request') throw new Error('no stop routed');
  // Its reply reaches no tab.
  expect(
    core.engineResponse(2, stop.routeId, {
      id: stop.routeId,
      ok: true,
      result: null,
    })
  ).toEqual([]);
});

it('keeps ordinary single-request updates immediate', () => {
  const { push } = resume([
    { id: 1, kind: 'write', query: '{ value }', data: { value: 1 } },
  ]);
  expect(
    push({ kind: 'cache-changed', revision: parseCacheRevision('1') })
  ).toEqual([
    { kind: 'broadcast-push', push: { kind: 'cache-changed', revision: '1' } },
  ]);
});

it('never holds hydration hints behind a streamed sync run that stays in flight', () => {
  const { push, reply } = resume([
    {
      id: 1,
      kind: 'sync-start',
      args: {
        url: 'https://api.example.test/stream',
        headers: {},
        pass: 'first',
        queries: {},
      },
    },
    { id: 2, kind: 'read', query: 'query Viewer { user { id } }' },
  ]);
  // Only the read is a reply that ends cache work, so each page's hint flushes.
  expect(
    push({ kind: 'cache-hydrated', revision: parseCacheRevision('1') })
  ).toEqual([
    {
      kind: 'broadcast-push',
      push: { kind: 'cache-hydrated', revision: '1' },
    },
  ]);
  expect(reply(1)).toHaveLength(1);
  expect(
    push({ kind: 'cache-hydrated', revision: parseCacheRevision('2') })
  ).toEqual([
    {
      kind: 'broadcast-push',
      push: { kind: 'cache-hydrated', revision: '2' },
    },
  ]);
  expect(reply(0)).toHaveLength(1);
});

it('flushes a held hint when the last read replies while a sync run stays in flight', () => {
  const { push, reply } = resume([
    {
      id: 1,
      kind: 'sync-start',
      args: {
        url: 'https://api.example.test/stream',
        headers: {},
        pass: 'first',
        queries: {},
      },
    },
    { id: 2, kind: 'read', query: 'query Viewer { user { id } }' },
    { id: 3, kind: 'read', query: 'query Viewer { user { id } }' },
  ]);
  // Two reads remain, so the page's hint waits for them.
  expect(
    push({ kind: 'cache-hydrated', revision: parseCacheRevision('1') })
  ).toEqual([]);
  expect(reply(1)).toEqual([
    {
      kind: 'deliver-response',
      tabId: 'a',
      response: { id: 2, ok: true, result: null },
    },
  ]);
  // The run's own request never counts as work still to reply.
  expect(reply(2)).toEqual([
    {
      kind: 'broadcast-push',
      push: { kind: 'cache-hydrated', revision: '1' },
    },
    {
      kind: 'deliver-response',
      tabId: 'a',
      response: { id: 3, ok: true, result: null },
    },
  ]);
});

it.each([
  [['a', 'b'], ['b', 'c'], ['b']],
  [['a'], undefined, undefined],
  [undefined, ['a'], undefined],
] as const)(
  'intersects unchangedViews across coalesced pushes (%j + %j -> %j)',
  (first, second, expected) => {
    const { push, reply } = resume([
      { id: 1, kind: 'write', query: '{ a }', data: { a: 1 } },
      { id: 2, kind: 'write', query: '{ b }', data: { b: 2 } },
    ]);
    push({
      kind: 'cache-hydrated',
      revision: parseCacheRevision('1'),
      ...(first === undefined ? {} : { unchangedViews: [...first] }),
    });
    reply(0);
    expect(
      push({
        kind: 'cache-hydrated',
        revision: parseCacheRevision('2'),
        ...(second === undefined ? {} : { unchangedViews: [...second] }),
      })
    ).toEqual([
      {
        kind: 'broadcast-push',
        push: {
          kind: 'cache-hydrated',
          revision: '2',
          ...(expected === undefined ? {} : { unchangedViews: [...expected] }),
        },
        coalescedCount: 2,
      },
    ]);
  }
);

it.each([
  ['cache-changed', 'g1', 'g1', 'g1'],
  ['cache-changed', 'g1', 'g2', undefined],
  ['cache-changed', 'g1', undefined, undefined],
  ['cache-changed', undefined, 'g1', undefined],
  ['cache-hydrated', 'g1', 'g1', 'g1'],
  ['cache-hydrated', 'g1', 'g2', undefined],
] as const)(
  'keeps a shared authority generation on a coalesced %s push (%s + %s -> %s)',
  (kind, first, second, expected) => {
    const { push, reply } = resume([
      { id: 1, kind: 'write', query: '{ a }', data: { a: 1 } },
      { id: 2, kind: 'write', query: '{ b }', data: { b: 2 } },
    ]);
    push({
      ...(first === undefined ? {} : { authorityGeneration: first }),
      kind,
      revision: parseCacheRevision('1'),
      unchangedViews: ['a'],
    });
    reply(0);
    expect(
      push({
        ...(second === undefined ? {} : { authorityGeneration: second }),
        kind,
        revision: parseCacheRevision('2'),
        unchangedViews: ['a'],
      })
    ).toEqual([
      {
        kind: 'broadcast-push',
        push: {
          ...(expected === undefined ? {} : { authorityGeneration: expected }),
          kind,
          revision: '2',
          unchangedViews: ['a'],
        },
        coalescedCount: 2,
      },
    ]);
  }
);
