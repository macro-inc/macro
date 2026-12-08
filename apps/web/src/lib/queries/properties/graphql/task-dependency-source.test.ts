import { createLiveQuery } from '@graphql-cache/solid/create-live-query';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import {
  createAnsweredReferences,
  createRelatedTaskStates,
  createTaskDependencyModel,
  createTaskDependencyQuery,
  TaskDependencyQueryContext,
} from '@property/queries/task-dependencies';
import type { EntityProperty } from '@property/types';
import { currentQueryAccount } from '@queries/auth/account-scope';
import { authKeys } from '@queries/auth/keys';
import { queryClient } from '@queries/client';
import { publishTaskPolicyChange } from '@queries/properties/task-policy-changes';
import { EntityPropertiesDocument } from '@service-storage/graphql/generated/graphql';
import { getGraphqlSoupClient } from '@service-storage/graphql-soup';
import {
  CombinedError,
  createClient,
  type Exchange,
  fetchExchange,
  getOperationName,
  gql,
  type OperationResult,
} from '@urql/core';
import { createEffect, createRoot, createSignal } from 'solid-js';
import { expect, it, onTestFinished, vi } from 'vitest';
import { filter, fromPromise, map, mergeMap, pipe } from 'wonka';
import { taskDependencyDelta } from './task-dependencies';

const fixture = vi.hoisted(() => ({
  client: undefined as ReturnType<typeof createClient> | undefined,
}));
vi.mock('@service-storage/graphql-soup', async () => ({
  mapGraphqlProperties: (await import('@queries/soup/graphql/record-fields'))
    .mapGraphqlProperties,
  getGraphqlSoupClient: () => {
    if (!fixture.client) throw new Error('missing test client');
    return fixture.client;
  },
}));

import { createTaskDependencyStatesSource } from '@property/queries/task-dependencies';

it.each([SYSTEM_PROPERTY_IDS.DEPENDS_ON, SYSTEM_PROPERTY_IDS.BLOCKING])(
  'captures only the opened draft changes for dependency %s',
  (propertyDefinitionId) => {
    const property: EntityProperty = {
      propertyId: 'assignment',
      propertyDefinitionId,
      displayName: 'Relationship',
      isMultiSelect: true,
      owner: { scope: 'system' },
      createdAt: new Date(0),
      updatedAt: new Date(0),
      valueType: 'ENTITY',
      value: [
        { entity_id: 'a', entity_type: 'TASK' },
        { entity_id: 'hidden', entity_type: 'TASK' },
      ],
    };
    const delta = taskDependencyDelta(property, {
      valueType: 'ENTITY',
      refs: [
        { entity_id: 'hidden', entity_type: 'TASK' },
        { entity_id: 'b', entity_type: 'TASK' },
      ],
    });
    // A later canonical update cannot turn an unobserved teammate link into a removal.
    property.value = [
      ...(property.value ?? []),
      { entity_id: 'teammate', entity_type: 'TASK' },
    ];
    expect(delta).toEqual({ addIds: ['b'], removeIds: ['a'] });
  }
);

it.each([
  { total: 1001, batches: [500, 500, 1] },
  { total: 2002, batches: [500, 500, 500, 500, 2] },
])(
  'loads $total facts in bounded requests and releases them when closed',
  async ({ total, batches }) => {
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
          if (requests.length === batches.length) submitted.resolve();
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
                  isBlocked: requests.length > batches.length,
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
      { length: total },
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
    expect(requests.map((request) => request.length)).toEqual(batches);
    expect(source.states().size).toBe(total);
    await source.refresh();
    expect(requests.map((request) => request.length)).toEqual([
      ...batches,
      ...batches,
    ]);
    expect(
      [...source.states().values()].every((state) => state.isBlocked)
    ).toBe(true);
    setSelected([]);
    expect(source.states().size).toBe(0);
  }
);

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

it('retries a failed batch with unchanged IDs and awaits its replacement', async () => {
  const id = '00000000-0000-4000-8000-000000000001';
  const failed = Promise.withResolvers<void>();
  const retrySent = Promise.withResolvers<void>();
  const retryResponse = Promise.withResolvers<void>();
  let requests = 0;
  const exchange: Exchange = () => (operations) =>
    pipe(
      operations,
      filter((operation) => operation.kind === 'query'),
      mergeMap((operation) => {
        requests++;
        if (requests === 1) {
          return fromPromise(
            Promise.resolve<OperationResult>({
              operation,
              stale: false,
              hasNext: false,
              error: new CombinedError({ networkError: new Error('offline') }),
            })
          );
        }
        if (requests === 3) {
          return fromPromise(
            Promise.resolve<OperationResult>({
              operation,
              stale: false,
              hasNext: false,
              error: new CombinedError({ networkError: new Error('offline') }),
            })
          );
        }
        retrySent.resolve();
        return fromPromise(
          retryResponse.promise.then(() => ({
            operation,
            stale: false,
            hasNext: false,
            data: {
              user: {
                id: 'viewer',
                taskDependencyStates: [
                  {
                    __typename: 'GraphqlTaskDependencyState',
                    id,
                    isBlocked: true,
                    openBlockerIds: [],
                    visibleBlockerIds: [],
                    properties: [],
                  },
                ],
              },
            },
          }))
        );
      })
    );
  fixture.client = createClient({
    url: 'https://example.test/graphql',
    exchanges: [exchange],
  });
  const source = createRoot((dispose) => {
    onTestFinished(dispose);
    const source = createTaskDependencyStatesSource(() => [id]);
    createEffect(() => {
      if (source.error()) failed.resolve();
    });
    return source;
  });
  await failed.promise;
  expect(source.states().size).toBe(0);
  expect(source.error()).toBeDefined();
  let refreshFinished = false;
  const refresh = (async () => {
    await source.refresh();
    refreshFinished = true;
  })();
  await retrySent.promise;
  expect(refreshFinished).toBe(false);
  retryResponse.resolve();
  await refresh;
  expect(refreshFinished).toBe(true);
  expect(requests).toBe(2);
  expect(source.error()).toBeUndefined();
  expect(source.states().get(id)?.isBlocked).toBe(true);
  await source.refresh();
  expect(source.error()).toBeDefined();
  expect(source.states().size).toBe(0);
  await source.refresh();
  expect(source.error()).toBeUndefined();
  expect(source.states().get(id)?.isBlocked).toBe(true);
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

it.each([
  { total: 1001, batches: 3 },
  { total: 2002, batches: 5 },
])(
  'refreshes only the active primary policy with $total related tasks',
  async ({ total, batches }) => {
    const ids = Array.from(
      { length: total },
      (_, index) =>
        `00000000-0000-4000-8000-${(index + 1).toString(16).padStart(12, '0')}`
    );
    const firstResponses = Promise.withResolvers<void>();
    const initialReady = Promise.withResolvers<void>();
    const initialDataReady = Promise.withResolvers<void>();
    const refreshed = Promise.withResolvers<void>();
    const freshData = Promise.withResolvers<void>();
    const accountResumed = Promise.withResolvers<void>();
    const requests: {
      kind: string;
      policy: string | undefined;
      rows: number;
      account: string | undefined;
    }[] = [];
    const responses: { fresh: boolean; rows: number }[] = [];
    const initialRequestCount = batches + 2;
    const exchange: Exchange = () => (operations) =>
      pipe(
        operations,
        filter((operation) => operation.kind === 'query'),
        mergeMap((operation) => {
          const name = getOperationName(operation.query);
          let kind: 'primary' | 'batch' | 'unrelated' = 'unrelated';
          if (name === 'EntityProperties') kind = 'primary';
          else if (name === 'TaskDependencyStates') kind = 'batch';
          const variables = operation.variables?.taskIds;
          const requestedIds = Array.isArray(variables)
            ? variables.filter((id): id is string => typeof id === 'string')
            : [];
          const rows = kind === 'batch' ? requestedIds.length : 1;
          requests.push({
            kind,
            policy: operation.context.requestPolicy,
            rows,
            account: currentQueryAccount()?.userId,
          });
          const isFresh = requests.length > initialRequestCount;
          if (requests.length === initialRequestCount) initialReady.resolve();
          if (isFresh) refreshed.resolve();
          if (requests.length === initialRequestCount + 2)
            accountResumed.resolve();
          const response = () => {
            responses.push({ fresh: isFresh, rows });
            const result = { operation, stale: false, hasNext: false };
            if (kind === 'batch') {
              return {
                ...result,
                data: {
                  user: {
                    id: 'viewer',
                    taskDependencyStates: requestedIds.map((id) => ({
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
            }
            if (kind === 'primary') {
              return {
                ...result,
                data: {
                  user: {
                    id: 'viewer',
                    soupEntity: {
                      __typename: 'GraphqlSoupDocument',
                      id: ids[0],
                      properties: [],
                      blockerTasks: [],
                      dependentTasks: [],
                      taskDependencies: {
                        __typename: 'GraphqlTaskDependencyState',
                        id: ids[0],
                        isBlocked: false,
                        completionPolicyEnabled: isFresh,
                        openBlockerIds: [],
                        visibleBlockerIds: [],
                        properties: [],
                      },
                    },
                  },
                },
              };
            }
            return { ...result, data: { user: { id: 'viewer' } } };
          };
          return fromPromise(
            (isFresh ? Promise.resolve() : firstResponses.promise).then(
              response
            )
          );
        })
      );
    fixture.client = createClient({
      url: 'https://example.test/graphql',
      exchanges: [exchange],
    });
    queryClient.setQueryData(authKeys.userInfo.queryKey, {
      id: 'account-a',
      authenticated: true,
    });
    onTestFinished(() =>
      queryClient.removeQueries({ queryKey: authKeys.userInfo.queryKey })
    );
    const account = currentQueryAccount();
    const unrelated = fixture.client
      .query(gql`query UnrelatedPolicyReader { user { id } }`, {})
      .subscribe(() => undefined);
    onTestFinished(() => unrelated.unsubscribe());
    const dispose = createRoot((dispose) => {
      const primary = createTaskDependencyQuery(() => ids[0]);
      const batch = createTaskDependencyStatesSource(() => ids);
      createEffect(() => {
        const loaded = batch.states().size;
        if (primary.data && loaded === total) initialDataReady.resolve();
        if (
          primary.data?.taskDependencies?.completionPolicyEnabled === true &&
          loaded === total
        )
          freshData.resolve();
      });
      return dispose;
    });
    onTestFinished(dispose);
    await initialReady.promise;
    firstResponses.resolve();
    await initialDataReady.promise;
    expect(
      requests
        .filter((request) => request.kind === 'batch')
        .map((request) => request.rows)
    ).toEqual(
      Array.from({ length: batches }, (_, index) =>
        Math.min(500, total - index * 500)
      )
    );
    queryClient.setQueryData(authKeys.userInfo.queryKey, {
      id: 'account-b',
      authenticated: true,
    });
    publishTaskPolicyChange(account);
    expect(requests).toHaveLength(initialRequestCount);
    queryClient.setQueryData(authKeys.userInfo.queryKey, {
      id: 'account-a',
      authenticated: true,
    });
    publishTaskPolicyChange(currentQueryAccount());
    await refreshed.promise;
    expect(requests.slice(initialRequestCount)).toEqual([
      {
        kind: 'primary',
        policy: 'cache-and-network',
        rows: 1,
        account: 'account-a',
      },
    ]);
    await freshData.promise;
    expect(responses.filter((response) => response.fresh)).toEqual([
      { fresh: true, rows: 1 },
    ]);
    publishTaskPolicyChange(currentQueryAccount());
    queryClient.setQueryData(authKeys.userInfo.queryKey, {
      id: 'account-b',
      authenticated: true,
    });
    await accountResumed.promise;
    expect(requests.slice(initialRequestCount + 1)).toEqual([
      {
        kind: 'primary',
        policy: 'cache-and-network',
        rows: 1,
        account: 'account-b',
      },
    ]);
    queryClient.setQueryData(authKeys.userInfo.queryKey, {
      id: 'account-a',
      authenticated: true,
    });
    dispose();
    publishTaskPolicyChange(currentQueryAccount());
    await Promise.resolve();
    expect(requests).toHaveLength(initialRequestCount + 2);
  }
);

it('rereads a pending shared primary policy through the network fallback', async () => {
  const id = '00000000-0000-4000-8000-000000000001';
  const first = Promise.withResolvers<Response>();
  const started = Promise.withResolvers<void>();
  const reread = Promise.withResolvers<void>();
  const ready = Promise.withResolvers<void>();
  let sends = 0;
  let firstSignal: AbortSignal | null | undefined;
  fixture.client = createClient({
    url: 'https://example.test/graphql',
    exchanges: [fetchExchange],
    fetch: async (_input, init) => {
      sends += 1;
      if (sends === 1) {
        firstSignal = init?.signal;
        started.resolve();
        return first.promise;
      }
      reread.resolve();
      return new Response(
        JSON.stringify({
          data: {
            user: {
              id: 'viewer',
              soupEntity: {
                __typename: 'GraphqlSoupDocument',
                id,
                properties: [],
                blockerTasks: [],
                dependentTasks: [],
                taskDependencies: {
                  __typename: 'GraphqlTaskDependencyState',
                  id,
                  isBlocked: true,
                  completionPolicyEnabled: true,
                  openBlockerIds: [],
                  visibleBlockerIds: [],
                  properties: [],
                },
              },
            },
          },
        }),
        { headers: { 'content-type': 'application/json' } }
      );
    },
  });
  queryClient.setQueryData(authKeys.userInfo.queryKey, {
    id: 'account-a',
    authenticated: true,
  });
  onTestFinished(() =>
    queryClient.removeQueries({ queryKey: authKeys.userInfo.queryKey })
  );
  const dispose = createRoot((dispose) => {
    const firstReader = createTaskDependencyQuery(() => id);
    const secondReader = createTaskDependencyQuery(() => id);
    createEffect(() => {
      if (
        firstReader.data?.taskDependencies?.completionPolicyEnabled === true &&
        secondReader.data?.taskDependencies?.completionPolicyEnabled === true
      )
        ready.resolve();
    });
    return dispose;
  });
  onTestFinished(dispose);
  await started.promise;
  publishTaskPolicyChange(currentQueryAccount());
  await reread.promise;
  await ready.promise;
  expect(sends).toBe(2);
  expect(firstSignal?.aborted).toBe(true);
  first.resolve(
    new Response(
      JSON.stringify({
        data: {
          user: {
            id: 'viewer',
            soupEntity: {
              __typename: 'GraphqlSoupDocument',
              id,
              properties: [],
              blockerTasks: [],
              dependentTasks: [],
              taskDependencies: {
                __typename: 'GraphqlTaskDependencyState',
                id,
                isBlocked: true,
                completionPolicyEnabled: false,
                openBlockerIds: [],
                visibleBlockerIds: [],
                properties: [],
              },
            },
          },
        },
      }),
      { headers: { 'content-type': 'application/json' } }
    )
  );
});

const taskUuid = (n: number) =>
  `00000000-0000-4000-8000-${n.toString(16).padStart(12, '0')}`;

const referenceProperty = (definitionId: string, ids: string[]) => ({
  __typename: 'GraphqlProperty' as const,
  id: `${definitionId}-assignment`,
  propertyDefinitionId: definitionId,
  displayName: 'Relationship',
  dataType: 'ENTITY',
  isMultiSelect: true,
  specificEntityType: 'TASK',
  isSystem: true,
  isMetadata: false,
  value: {
    __typename: 'GraphqlEntityReferencePropertyValue' as const,
    references: ids.map((entityId) => ({
      entityId,
      entityType: 'DOCUMENT',
      specificMessageId: null,
    })),
  },
});

const dependencyState = (
  id: string,
  extra: Partial<{
    visibleBlockerIds: string[];
    properties: ReturnType<typeof referenceProperty>[];
    completionPolicyEnabled: boolean;
  }> = {}
) => ({
  __typename: 'GraphqlTaskDependencyState',
  id,
  isBlocked: false,
  openBlockerIds: [],
  visibleBlockerIds: [],
  properties: [],
  ...extra,
});

/** Answers every query from `answer` and records each operation it sends. */
function recordingClient(answer: (name: string, ids: string[]) => unknown) {
  const sent: { name: string; ids: string[] }[] = [];
  const exchange: Exchange = () => (operations) =>
    pipe(
      operations,
      filter((operation) => operation.kind === 'query'),
      mergeMap((operation) => {
        const name = getOperationName(operation.query) ?? '';
        const taskIds = operation.variables?.taskIds;
        const ids = Array.isArray(taskIds) ? taskIds.map(String) : [];
        sent.push({ name, ids });
        return fromPromise(
          Promise.resolve({
            operation,
            stale: false,
            hasNext: false,
            data: answer(name, ids),
          } as OperationResult)
        );
      })
    );
  fixture.client = createClient({
    url: 'https://example.test/graphql',
    exchanges: [exchange],
  });
  return sent;
}

it('dependency readers share the task properties read and its related states', async () => {
  const task = taskUuid(1);
  const blocker = taskUuid(2);
  const hidden = taskUuid(3);
  const dependent = taskUuid(4);
  const unreadable = taskUuid(5);
  const sent = recordingClient(() => ({
    user: {
      id: 'viewer',
      soupEntity: {
        __typename: 'GraphqlSoupDocument',
        id: task,
        properties: [],
        taskDependencies: dependencyState(task, {
          completionPolicyEnabled: true,
          visibleBlockerIds: [blocker],
          properties: [
            referenceProperty(SYSTEM_PROPERTY_IDS.DEPENDS_ON, [
              blocker,
              hidden,
            ]),
            referenceProperty(SYSTEM_PROPERTY_IDS.BLOCKING, [
              dependent,
              unreadable,
            ]),
          ],
        }),
        blockerTasks: [dependencyState(blocker)],
        dependentTasks: [dependencyState(dependent)],
      },
    },
  }));
  const ready = Promise.withResolvers<void>();
  let model: ReturnType<typeof createTaskDependencyModel> | undefined;
  const dispose = createRoot((dispose) => {
    // The open task's own properties read, as useEntityProperties makes it.
    const properties = createLiveQuery(
      EntityPropertiesDocument,
      () => ({ input: { entityType: 'DOCUMENT' as const, entityId: task } }),
      () => ({
        client: getGraphqlSoupClient(),
        requestPolicy: 'cache-and-network',
      })
    );
    const status = createTaskDependencyQuery(() => task);
    model = createTaskDependencyModel(() => task);
    const hover = createTaskDependencyModel(() => task, 'blockers');
    createEffect(() => {
      if (
        properties.data &&
        status.data &&
        hover
          .blockers()
          .every((member) => !member.visible || member.factsKnown) &&
        model?.blockers().some((member) => member.factsKnown) &&
        model?.blocking().length
      )
        ready.resolve();
    });
    return dispose;
  });
  onTestFinished(dispose);
  await ready.promise;
  expect(sent.map((operation) => operation.name)).toEqual(['EntityProperties']);
  expect(model?.blockers()).toEqual([
    {
      id: blocker,
      visible: true,
      factsKnown: true,
      statusId: undefined,
      blocked: false,
    },
    {
      id: hidden,
      visible: false,
      factsKnown: false,
      statusId: undefined,
      blocked: undefined,
    },
  ]);
  expect(model?.blocking().map((member) => member.id)).toEqual([dependent]);
  expect(model?.pending()).toBe(false);
});

it('every reader reads a related task a write added after the task read, however late it mounts', async () => {
  const task = taskUuid(1);
  const blocker = taskUuid(2);
  const unreadable = taskUuid(3);
  const added = taskUuid(4);
  const sent = recordingClient((_name, ids) => ({
    user: {
      id: 'viewer',
      taskDependencyStates: ids.map((id) => dependencyState(id)),
    },
  }));
  // The task read lists only the blocker it can read; its record also
  // references a task the viewer cannot read.
  const read = (references: string[]) => ({
    __typename: 'GraphqlSoupDocument' as const,
    id: task,
    taskDependencies: dependencyState(task, {
      properties: [
        referenceProperty(SYSTEM_PROPERTY_IDS.DEPENDS_ON, references),
      ],
    }),
    blockerTasks: [dependencyState(blocker)],
    dependentTasks: [],
  });
  const [entity, setEntity] = createSignal(read([blocker, unreadable]));
  const [lateMounted, setLateMounted] = createSignal(false);
  const referenced = () =>
    entity().taskDependencies.properties.flatMap((property) =>
      property.value.references.map((reference) => reference.entityId)
    );
  const [readers, setReaders] = createSignal<
    ReturnType<typeof createRelatedTaskStates>[]
  >([]);
  const loaded = Promise.withResolvers<void>();
  const dispose = createRoot((dispose) => {
    const query = {
      get data() {
        return entity();
      },
      error: undefined,
      isLoading: false,
      refetch: () => undefined,
      answered: createAnsweredReferences(entity as never),
    } as unknown as Parameters<typeof createRelatedTaskStates>[0];
    setReaders([createRelatedTaskStates(query, referenced)]);
    createEffect(() => {
      if (lateMounted())
        setReaders((current) => [
          ...current,
          createRelatedTaskStates(query, referenced),
        ]);
    });
    createEffect(() => {
      if (
        readers().length === 2 &&
        readers().every((reader) => reader.states().has(added))
      )
        loaded.resolve();
    });
    return dispose;
  });
  onTestFinished(dispose);
  await Promise.resolve();
  // The unreadable reference was answered by the task read: no request.
  expect(sent).toEqual([]);
  expect([...readers()[0].states().keys()]).toEqual([blocker]);
  // A write adds a blocker to the task's record, not to the read's lists.
  setEntity(read([blocker, unreadable, added]));
  // A reader mounting after the write still reads the added task.
  setLateMounted(true);
  await loaded.promise;
  expect(sent.every((op) => op.name === 'TaskDependencyStates')).toBe(true);
  expect([...new Set(sent.flatMap((op) => op.ids))]).toEqual([added]);
});

it.each([{ degree: 50 }, { degree: 100 }])(
  'opening a task with $degree blockers and dependents sends one read',
  async ({ degree }) => {
    const task = taskUuid(1);
    const blockers = Array.from({ length: degree }, (_, i) => taskUuid(10 + i));
    const dependents = Array.from({ length: degree }, (_, i) =>
      taskUuid(10_000 + i)
    );
    let records = 0;
    const sent = recordingClient(() => {
      records = 1 + blockers.length + dependents.length;
      return {
        user: {
          id: 'viewer',
          soupEntity: {
            __typename: 'GraphqlSoupDocument',
            id: task,
            properties: [],
            taskDependencies: dependencyState(task, {
              completionPolicyEnabled: false,
              visibleBlockerIds: blockers,
              properties: [
                referenceProperty(SYSTEM_PROPERTY_IDS.DEPENDS_ON, blockers),
                referenceProperty(SYSTEM_PROPERTY_IDS.BLOCKING, dependents),
              ],
            }),
            blockerTasks: blockers.map((id) => dependencyState(id)),
            dependentTasks: dependents.map((id) => dependencyState(id)),
          },
        },
      };
    });
    const ready = Promise.withResolvers<void>();
    let model: ReturnType<typeof createTaskDependencyModel> | undefined;
    const dispose = createRoot((dispose) => {
      model = createTaskDependencyModel(() => task);
      const status = createTaskDependencyQuery(() => task);
      createEffect(() => {
        if (
          status.data &&
          model?.blockers().filter((member) => member.factsKnown).length ===
            degree &&
          model.blocking().length === degree
        )
          ready.resolve();
      });
      return dispose;
    });
    onTestFinished(dispose);
    await ready.promise;
    // One read at either size: no related-state batches, whatever the degree.
    expect(sent.map((operation) => operation.name)).toEqual([
      'EntityProperties',
    ]);
    expect(records).toBe(1 + 2 * degree);
    expect(model?.blockers()).toHaveLength(degree);
  }
);

it('a reader mounting under the task host after its read uses the host query', async () => {
  const task = taskUuid(1);
  const sent = recordingClient(() => ({
    user: {
      id: 'viewer',
      soupEntity: {
        __typename: 'GraphqlSoupDocument',
        id: task,
        properties: [],
        taskDependencies: dependencyState(task, {
          completionPolicyEnabled: true,
        }),
        blockerTasks: [],
        dependentTasks: [],
      },
    },
  }));
  const hostLoaded = Promise.withResolvers<void>();
  const [mounted, setMounted] = createSignal(false);
  let late: ReturnType<typeof createTaskDependencyQuery> | undefined;
  const dispose = createRoot((dispose) => {
    const host = createTaskDependencyQuery(() => task);
    createEffect(() => {
      if (host.data) hostLoaded.resolve();
    });
    TaskDependencyQueryContext.Provider({
      value: { taskId: task, query: host },
      get children() {
        createEffect(() => {
          if (mounted()) late = createTaskDependencyQuery(() => task);
        });
        return null;
      },
    });
    return dispose;
  });
  onTestFinished(dispose);
  await hostLoaded.promise;
  setMounted(true);
  await Promise.resolve();
  expect(late?.data?.taskDependencies?.completionPolicyEnabled).toBe(true);
  expect(sent.map((operation) => operation.name)).toEqual(['EntityProperties']);
});
