import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import { createTaskDependencyEditAccess } from '@property/queries/task-dependency-edit-access';
import {
  CombinedError,
  createClient,
  type Exchange,
  type OperationResult,
} from '@urql/core';
import { createEffect, createRoot, createSignal } from 'solid-js';
import { expect, it, onTestFinished, vi } from 'vitest';
import { filter, fromPromise, makeSubject, map, mergeMap, pipe } from 'wonka';

const fixture = vi.hoisted(() => ({
  client: undefined as ReturnType<typeof createClient> | undefined,
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: () => {
    if (!fixture.client) throw new Error('missing test client');
    return fixture.client;
  },
}));

import { createTaskDependencyStatesSource } from '@property/queries/task-dependencies';

it('loads 1001 task facts in three requests and releases facts when the search closes', async () => {
  const requests: string[][] = [];
  const submitted = Promise.withResolvers<void>();
  const exchange: Exchange = () => (operations) =>
    pipe(
      operations,
      filter((operation) => operation.kind === 'query'),
      map((operation) => {
        const raw: unknown = operation.variables?.taskIds;
        const ids = Array.isArray(raw)
          ? raw.filter((id: unknown): id is string => typeof id === 'string')
          : [];
        requests.push(ids);
        if (requests.length === 3) submitted.resolve();
        return {
          operation,
          stale: false,
          hasNext: false,
          data: {
            user: {
              id: 'viewer',
              taskDependencyStates: ids.map((id) => ({
                __typename: 'GraphqlTaskDependencyState',
                id,
                isBlocked: false,
                openBlockerIds: [],
                visibleBlockerIds: [],
                properties: [],
              })),
            },
          },
        };
      })
    );
  fixture.client = createClient({
    url: 'https://example.test/graphql',
    exchanges: [exchange],
  });
  const ids = Array.from(
    { length: 1001 },
    (_, index) =>
      `00000000-0000-4000-8000-${index.toString(16).padStart(12, '0')}`
  );
  const [selected, setSelected] = createSignal([
    ...ids,
    ids[0],
    'optimistic-task',
  ]);
  const source = createRoot((dispose) => {
    onTestFinished(dispose);
    return createTaskDependencyStatesSource(selected);
  });
  await submitted.promise;
  expect(requests.map((request) => request.length)).toEqual([500, 500, 1]);
  expect(source.states().size).toBe(1001);
  setSelected([]);
  expect(source.states().size).toBe(0);
});

it('keeps sealed arrival-order batches when later pages append smaller IDs', async () => {
  const requests: string[][] = [];
  const initialReady = Promise.withResolvers<void>();
  const appendedReady = Promise.withResolvers<void>();
  const exchange: Exchange = () => (operations) =>
    pipe(
      operations,
      filter((operation) => operation.kind === 'query'),
      map((operation) => {
        const raw: unknown = operation.variables?.taskIds;
        const ids = Array.isArray(raw)
          ? raw.filter((id: unknown): id is string => typeof id === 'string')
          : [];
        requests.push(ids);
        return {
          operation,
          stale: false,
          hasNext: false,
          data: {
            user: {
              id: 'viewer',
              taskDependencyStates: ids.map((id) => ({
                __typename: 'GraphqlTaskDependencyState',
                id,
                isBlocked: false,
                openBlockerIds: [],
                visibleBlockerIds: [],
                properties: [],
              })),
            },
          },
        };
      })
    );
  fixture.client = createClient({
    url: 'https://example.test/graphql',
    exchanges: [exchange],
  });
  const initial = Array.from(
    { length: 500 },
    (_, index) =>
      `00000000-0000-4000-8000-${(1500 - index).toString(16).padStart(12, '0')}`
  );
  const appended = Array.from(
    { length: 10 },
    (_, index) =>
      `00000000-0000-4000-8000-${(10 - index).toString(16).padStart(12, '0')}`
  );
  const [selected, setSelected] = createSignal(initial);
  const source = createRoot((dispose) => {
    onTestFinished(dispose);
    const source = createTaskDependencyStatesSource(selected);
    createEffect(() => {
      if (source.states().size === 500) initialReady.resolve();
      if (source.states().size === 510) appendedReady.resolve();
    });
    return source;
  });
  await initialReady.promise;
  expect(requests[0]).toEqual(initial);
  setSelected([...initial, ...appended]);
  await appendedReady.promise;
  expect(requests).toEqual([initial, appended]);
  expect(source.states().size).toBe(510);
});

it('tracks pending batch status without reading suspending data', async () => {
  const response = Promise.withResolvers<void>();
  const settled = Promise.withResolvers<void>();
  const exchange: Exchange = () => (operations) =>
    pipe(
      operations,
      filter((operation) => operation.kind === 'query'),
      mergeMap((operation) =>
        fromPromise(
          response.promise.then(() => ({
            operation,
            stale: false,
            hasNext: false,
            data: { user: { id: 'viewer', taskDependencyStates: [] } },
          }))
        )
      )
    );
  fixture.client = createClient({
    url: 'https://example.test/graphql',
    exchanges: [exchange],
  });
  const [ids, setIds] = createSignal(['00000000-0000-4000-8000-000000000001']);
  const source = createRoot((dispose) => {
    onTestFinished(dispose);
    const source = createTaskDependencyStatesSource(ids);
    createEffect(() => {
      if (!source.pending()) settled.resolve();
    });
    return source;
  });
  expect(source.pending()).toBe(true);
  response.resolve();
  await settled.promise;
  expect(source.pending()).toBe(false);
  setIds([]);
  expect(source.pending()).toBe(false);
});

type PermissionRequest = {
  ids: string[];
  reply: (
    permissions: Readonly<Record<string, 'EDIT' | 'OWNER' | 'VIEW'>>,
    error?: CombinedError
  ) => void;
};

function documentIds(value: unknown): string[] {
  if (!value || typeof value !== 'object') return [];
  if ('id' in value && typeof value.id === 'string') return [value.id];
  return Object.values(value).flatMap(documentIds);
}

function permissionTransport() {
  const queued: PermissionRequest[] = [];
  const waiting: ((request: PermissionRequest) => void)[] = [];
  let count = 0;
  const exchange: Exchange = () => (operations) =>
    pipe(
      operations,
      filter((operation) => operation.kind === 'query'),
      mergeMap((operation) => {
        count += 1;
        const response = makeSubject<OperationResult>();
        const request: PermissionRequest = {
          ids: documentIds(
            operation.variables?.input.initial.filters.documentFilter
          ),
          reply: (permissions, error) =>
            response.next({
              operation,
              stale: false,
              hasNext: false,
              error,
              data: error
                ? undefined
                : {
                    user: {
                      id: 'viewer',
                      soup: {
                        items: Object.entries(permissions).map(
                          ([id, accessLevel]) => ({
                            __typename: 'GraphqlSoupDocument',
                            id,
                            viewerPermission: {
                              __typename: 'GraphqlAccessLevelPermission',
                              accessLevel,
                            },
                          })
                        ),
                      },
                    },
                  },
            }),
        };
        const next = waiting.shift();
        if (next) next(request);
        else queued.push(request);
        return response.source;
      })
    );
  fixture.client = createClient({
    url: 'https://example.test/graphql',
    exchanges: [exchange],
  });
  return {
    count: () => count,
    next: () => {
      const request = queued.shift();
      if (request) return Promise.resolve(request);
      const next = Promise.withResolvers<PermissionRequest>();
      waiting.push(next.resolve);
      return next.promise;
    },
  };
}

it('requires editable permission only after the picker opens and never grants unseen tasks', async () => {
  const transport = permissionTransport();
  const [enabled, setEnabled] = createSignal(false);
  const source = createRoot((dispose) => {
    onTestFinished(dispose);
    return createTaskDependencyEditAccess(
      () => ['edit', 'owner', 'view', 'missing'],
      enabled
    );
  });
  expect(transport.count()).toBe(0);
  expect(source.isEligible('edit')).toBe(false);
  setEnabled(true);
  const request = await transport.next();
  request.reply({ edit: 'EDIT', owner: 'OWNER', view: 'VIEW', unseen: 'EDIT' });
  await Promise.resolve();
  expect(source.isEligible('edit')).toBe(true);
  expect(source.isEligible('owner')).toBe(true);
  expect(source.isEligible('view')).toBe(false);
  expect(source.isEligible('missing')).toBe(false);
  expect(source.isEligible('unseen')).toBe(false);
});

it.each([500, 1000])(
  'bounds permission pages independently of %i loaded tasks',
  async (count) => {
    const transport = permissionTransport();
    const tasks = Array.from({ length: count }, (_, index) => `task-${index}`);
    const [ids, setIds] = createSignal(tasks);
    const source = createRoot((dispose) => {
      onTestFinished(dispose);
      return createTaskDependencyEditAccess(ids, () => true);
    });
    const first = await transport.next();
    expect(first.ids).toHaveLength(50);
    first.reply(Object.fromEntries(first.ids.map((id) => [id, 'EDIT'])));
    await Promise.resolve();
    expect(source.isEligible('task-49')).toBe(true);
    expect(source.isEligible('task-50')).toBe(false);
    setIds([...tasks]);
    expect(transport.count()).toBe(1);
    const pending = source.loadMore();
    const second = await transport.next();
    expect(second.ids).toHaveLength(50);
    second.reply(Object.fromEntries(second.ids.map((id) => [id, 'EDIT'])));
    await pending;
    expect(source.isEligible('task-99')).toBe(true);
    expect(source.isEligible('task-49')).toBe(true);
    expect(source.isEligible('task-100')).toBe(false);
    expect(transport.count()).toBe(2);
  }
);

it('repairs replacement pages, preserves appends, and drops removed permission immediately', async () => {
  const transport = permissionTransport();
  const tasks = Array.from({ length: 100 }, (_, index) => `task-${index}`);
  const replacement = Array.from(
    { length: 50 },
    (_, index) => `replacement-${index}`
  );
  const [ids, setIds] = createSignal(tasks);
  const source = createRoot((dispose) => {
    onTestFinished(dispose);
    return createTaskDependencyEditAccess(ids, () => true);
  });
  const first = await transport.next();
  first.reply(Object.fromEntries(first.ids.map((id) => [id, 'EDIT'])));
  await Promise.resolve();
  const pending = source.loadMore();
  const second = await transport.next();
  second.reply(Object.fromEntries(second.ids.map((id) => [id, 'EDIT'])));
  await pending;
  expect(source.isEligible('task-99')).toBe(true);
  setIds([...tasks.slice(0, 50), ...replacement]);
  expect(source.isEligible('task-99')).toBe(false);
  const repaired = await transport.next();
  expect(new Set(repaired.ids)).toEqual(new Set(replacement));
  repaired.reply(Object.fromEntries(repaired.ids.map((id) => [id, 'EDIT'])));
  await Promise.resolve();
  expect(source.isEligible('replacement-49')).toBe(true);
  expect(source.isEligible('task-49')).toBe(true);
  setIds([...tasks.slice(0, 50), ...replacement, 'appended-task']);
  expect(transport.count()).toBe(3);
  const appended = source.loadMore();
  const last = await transport.next();
  expect(last.ids).toEqual(['appended-task']);
  last.reply({ 'appended-task': 'OWNER' });
  await appended;
  expect(source.isEligible('appended-task')).toBe(true);
  setIds([...tasks.slice(0, 50), ...replacement]);
  expect(source.isEligible('appended-task')).toBe(false);
  expect(transport.count()).toBe(4);
});

it('offers standard retry after a failed permission read', async () => {
  const transport = permissionTransport();
  const source = createRoot((dispose) => {
    onTestFinished(dispose);
    return createTaskDependencyEditAccess(
      () => ['task'],
      () => true
    );
  });
  const first = await transport.next();
  first.reply({}, new CombinedError({ networkError: new Error('offline') }));
  await Promise.resolve();
  expect(source.isEligible('task')).toBe(false);
  expect(source.error()).toBeTruthy();
  expect(transport.count()).toBe(1);
  const pending = source.retry();
  const retried = await transport.next();
  retried.reply({ task: 'EDIT' });
  await pending;
  expect(source.isEligible('task')).toBe(true);
  expect(transport.count()).toBe(2);
});

it('rejects old authorization answers after A-to-B-to-A account retirement', async () => {
  const transport = permissionTransport();
  const source = createRoot((dispose) => {
    onTestFinished(dispose);
    return createTaskDependencyEditAccess(
      () => ['task'],
      () => true
    );
  });
  const first = await transport.next();
  await cacheSessionGeneration.transition(async () => {});
  const second = await transport.next();
  await cacheSessionGeneration.transition(async () => {});
  const third = await transport.next();
  first.reply({ task: 'EDIT' });
  second.reply({ task: 'EDIT' });
  await Promise.resolve();
  expect(source.isEligible('task')).toBe(false);
  third.reply({ task: 'OWNER' });
  await Promise.resolve();
  expect(source.isEligible('task')).toBe(true);
});
