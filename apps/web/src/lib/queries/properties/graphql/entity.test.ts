import type * as FeatureFlags from '@core/constant/featureFlags';
import { fireAndForget } from '@core/util/fireAndForget';
import { buildDueDateDefaultProperty } from '@entity/extractors-property/property-helpers';
import { optimisticContextOf } from '@graphql-cache/exchange/optimistic';
import { cacheSessionExchange } from '@graphql-cache/exchange/session-exchange';
import type { CacheHost } from '@graphql-cache/host/types';
import type { MutationSettlement } from '@graphql-cache/protocol';
import { cacheSessionGeneration } from '@graphql-cache/session-generation';
import type { TraceContext } from '@macro-inc/observability';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { Property } from '@property/types';
import { registerGraphqlSoupRevalidations } from '@queries/soup/graphql/active-queries';
import type { EntityType } from '@service-properties/generated/schemas/entityType';
import type { SoupProperty } from '@service-storage/generated/schemas/soupProperty';
import { GroupSoupDocument } from '@service-storage/graphql/generated/graphql';
import {
  type Client,
  createClient,
  type Exchange,
  type Operation,
  type OperationResult,
} from '@urql/core';
import { createRoot, createSignal } from 'solid-js';
import { validate as validateUuid } from 'uuid';
import {
  afterEach,
  beforeEach,
  describe,
  expect,
  it,
  onTestFinished,
  vi,
} from 'vitest';
import { filter, fromValue, makeSubject, mergeMap, pipe } from 'wonka';

const graphqlClientState = vi.hoisted(() => ({
  current: undefined as Client | undefined,
  host: undefined as CacheHost | undefined,
}));
const mapGraphqlPropertiesMock = vi.hoisted(() => vi.fn());

// `enable-whole-day-dates` as each test sets it; every other flag as usual.
const flags = vi.hoisted(() => ({ wholeDays: false }));
vi.mock('@core/constant/featureFlags', async (importOriginal) => {
  const actual = await importOriginal<typeof FeatureFlags>();
  return {
    ...actual,
    isFeatureEnabled: (flag: FeatureFlags.Flag) =>
      'key' in flag && flag.key === actual.enableWholeDayDates.key
        ? flags.wholeDays
        : actual.isFeatureEnabled(flag),
  };
});
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: () => {
    if (!graphqlClientState.current) throw new Error('GraphQL client not set');
    return graphqlClientState.current;
  },
  getGraphqlCacheHost: () => graphqlClientState.host,
}));
vi.mock('@queries/soup/graphql/record-fields', () => ({
  mapGraphqlProperties: mapGraphqlPropertiesMock,
}));

import {
  buildEntityPropertiesInput,
  createGraphqlAddEntityPropertyMutation,
  createGraphqlBulkSaveEntityPropertiesMutation,
  createGraphqlEntityPropertiesQuery,
  entityPropertyOptimisticMutationUuid,
  mapGraphqlEntityProperties,
  refetchGraphqlInitiativeProperties,
  toGraphqlSetPropertyValue,
} from './entity';
import { readUneditableDependencyTask } from './task-dependencies';

type ControlledRequest = {
  operation: Operation;
  next: (result?: Pick<OperationResult, 'data' | 'error'>) => void;
};

function makeControlledClient(withSessionExchange = true) {
  const requests: ControlledRequest[] = [];
  const exchange: Exchange = () => (operations$) =>
    pipe(
      operations$,
      filter((operation) => operation.kind === 'query'),
      mergeMap((operation) => {
        const subject = makeSubject<OperationResult>();
        requests.push({
          operation,
          next: (result = {}) =>
            subject.next({
              operation,
              data: result.data,
              error: result.error,
              stale: false,
              hasNext: false,
            }),
        });
        return subject.source;
      })
    );
  const client = createClient({
    url: 'https://example.test/graphql',
    exchanges: withSessionExchange
      ? [cacheSessionExchange, exchange]
      : [exchange],
  });
  graphqlClientState.current = client;
  return { client, requests };
}

function makeSettlementHost() {
  const listeners = new Set<(settlement: MutationSettlement) => void>();
  const unsubscribe = vi.fn();
  const unsubscribeGeneration = vi.fn();
  graphqlClientState.host = {
    inspectQuery: vi.fn(async () => []),
    inspectQueryVariants: vi.fn(async () => []),
    onMutationSettled(callback: (settlement: MutationSettlement) => void) {
      listeners.add(callback);
      return () => {
        listeners.delete(callback);
        unsubscribe();
      };
    },
    onCacheGenerationChanged: () => unsubscribeGeneration,
  } as unknown as CacheHost;
  return {
    emit: (settlement: MutationSettlement) => {
      for (const callback of listeners) callback(settlement);
    },
    unsubscribe,
    unsubscribeGeneration,
  };
}

afterEach(() => {
  graphqlClientState.host = undefined;
});

const EMPTY_DATA = {
  user: { id: 'user-1', soupEntity: null },
};

it('keeps consecutive unsent dependency deltas as distinct commands', async () => {
  const requests: ControlledRequest[] = [];
  const uuids: string[] = [];
  const exchange: Exchange = () => (operations) =>
    pipe(
      operations,
      filter((operation) => operation.kind === 'mutation'),
      mergeMap((operation) => {
        const uuid = optimisticContextOf(operation)?.uuid;
        if (!uuid) throw new Error('missing authored mutation identity');
        uuids.push(uuid);
        const subject = makeSubject<OperationResult>();
        requests.push({
          operation,
          next: (result = {}) =>
            subject.next({
              operation,
              ...result,
              stale: false,
              hasNext: false,
            }),
        });
        const acknowledge = operation.context.normalizedCacheOptimisticEnqueued;
        if (typeof acknowledge === 'function') acknowledge();
        return subject.source;
      })
    );
  graphqlClientState.current = createClient({
    url: 'https://example.test/graphql',
    exchanges: [exchange],
  });
  const save = createRoot((dispose) => {
    onTestFinished(dispose);
    return createGraphqlBulkSaveEntityPropertiesMutation();
  });
  const b = { entity_id: 'blocker-b', entity_type: 'TASK' as const };
  const c = { entity_id: 'blocker-c', entity_type: 'TASK' as const };
  const property = {
    propertyId: 'assignment',
    propertyDefinitionId: SYSTEM_PROPERTY_IDS.DEPENDS_ON,
    displayName: 'Blocked by',
    isMultiSelect: true,
    owner: { scope: 'system' as const },
    createdAt: new Date(0),
    updatedAt: new Date(0),
    valueType: 'ENTITY' as const,
    value: [],
  };
  const pending = save.mutateAsync({
    properties: [
      {
        entityType: 'TASK',
        entityId: 'task',
        property,
        apiValues: { valueType: 'ENTITY', refs: [b] },
      },
      {
        entityType: 'TASK',
        entityId: 'task',
        property: { ...property, value: [b] },
        apiValues: { valueType: 'ENTITY', refs: [b, c] },
      },
    ],
  });
  await vi.waitFor(() => expect(requests).toHaveLength(2));
  expect(new Set(uuids).size).toBe(2);
  expect(requests[0].operation.variables?.input).toMatchObject({
    addIds: ['blocker-b'],
    removeIds: [],
  });
  expect(requests[1].operation.variables?.input).toMatchObject({
    addIds: ['blocker-c'],
    removeIds: [],
  });
  for (const request of requests)
    request.next({
      data: {
        setTaskProperty: {
          property: { id: 'assignment' },
          effectsComplete: true,
        },
      },
    });
  await pending;
});

describe('buildEntityPropertiesInput', () => {
  it.each([
    ['DOCUMENT', 'DOCUMENT'],
    ['TASK', 'DOCUMENT'],
    ['INITIATIVE', 'INITIATIVE'],
    ['PROJECT', 'PROJECT'],
    ['CHAT', 'CHAT'],
    ['THREAD', 'EMAIL_THREAD'],
    ['CHANNEL', 'CHANNEL'],
    ['CALL_RECORD', 'CALL'],
    ['COMPANY', 'CRM_COMPANY'],
    ['CONTACT', 'CRM_CONTACT'],
    ['CALENDAR_EVENT', 'CALENDAR_EVENT'],
    ['DATABASE_ROW', 'DATABASE_ROW'],
  ] as const)('reads one %s as a %s Soup entity', (entityType, soupType) => {
    expect(buildEntityPropertiesInput(entityType, 'entity-1')).toEqual({
      entityType: soupType,
      entityId: 'entity-1',
    });
  });

  it('returns undefined for USER, which carries no Soup properties', () => {
    expect(buildEntityPropertiesInput('USER', 'entity-1')).toBeUndefined();
  });

  it('loads nothing for an entity type a newer service added', () => {
    const fromNewerService = JSON.parse('"AGENT_SESSION"');

    expect(
      buildEntityPropertiesInput(fromNewerService, 'entity-1')
    ).toBeUndefined();
  });
});

describe('mapGraphqlEntityProperties', () => {
  beforeEach(() => {
    vi.clearAllMocks();
  });

  it('maps only the requested entity properties', () => {
    const property = { id: 'property-1' };
    const mapped = [{ id: 'property-1' }] as SoupProperty[];
    mapGraphqlPropertiesMock.mockReturnValue(mapped);

    expect(
      mapGraphqlEntityProperties(
        {
          user: {
            id: 'user-1',
            soupEntity: {
              __typename: 'GraphqlSoupDocument',
              id: 'entity-1',
              properties: [property],
            },
          },
        } as never,
        'entity-1'
      )
    ).toBe(mapped);
    expect(mapGraphqlPropertiesMock).toHaveBeenCalledWith([property]);
  });

  it('maps an entity the viewer cannot see, or a different entity, as no properties', () => {
    mapGraphqlPropertiesMock.mockReturnValue([]);
    const other = {
      __typename: 'GraphqlSoupDocument',
      id: 'other-entity',
      properties: [{ id: 'property-1' }],
    };

    for (const soupEntity of [null, other]) {
      expect(
        mapGraphqlEntityProperties(
          { user: { id: 'user-1', soupEntity } } as never,
          'entity-1'
        )
      ).toEqual([]);
    }
    expect(mapGraphqlPropertiesMock).toHaveBeenNthCalledWith(1, []);
    expect(mapGraphqlPropertiesMock).toHaveBeenNthCalledWith(2, []);
  });

  it('retains the not-yet-loaded distinction', () => {
    expect(mapGraphqlEntityProperties(undefined, 'entity-1')).toBeUndefined();
    expect(
      mapGraphqlEntityProperties(
        { user: { id: 'user-1' } } as never,
        'entity-1'
      )
    ).toBeUndefined();
    expect(mapGraphqlPropertiesMock).not.toHaveBeenCalled();
  });
});

describe('entityPropertyOptimisticMutationUuid', () => {
  it('is stable per property slot and distinct across slots', () => {
    const args = {
      entityType: 'DOCUMENT' as const,
      entityId: 'document-1',
      propertyDefinitionId: 'property-1',
    };
    const uuid = entityPropertyOptimisticMutationUuid(args);

    expect(validateUuid(uuid)).toBe(true);
    expect(entityPropertyOptimisticMutationUuid(args)).toBe(uuid);
    expect(
      entityPropertyOptimisticMutationUuid({
        ...args,
        propertyDefinitionId: 'property-2',
      })
    ).not.toBe(uuid);
    expect(
      entityPropertyOptimisticMutationUuid({
        ...args,
        entityId: 'document-1:property',
        propertyDefinitionId: '1',
      })
    ).not.toBe(
      entityPropertyOptimisticMutationUuid({
        ...args,
        entityId: 'document-1',
        propertyDefinitionId: 'property:1',
      })
    );
  });
});

describe('toGraphqlSetPropertyValue', () => {
  it('refuses to send a value type this build does not know', () => {
    const fromNewerBuild = JSON.parse('{"type":"color","value":"#ff0000"}');

    expect(() => toGraphqlSetPropertyValue(fromNewerBuild)).toThrow(
      'Unsupported property value type: color'
    );
  });
});

describe('GraphQL entity property mutations', () => {
  let dispose: (() => void) | undefined;

  afterEach(() => dispose?.());

  it('executes add mutations through the urql-solid adapter', async () => {
    const property = { id: 'property-1' };
    const mutation = vi.fn(
      (
        _document: unknown,
        _variables: unknown,
        context: Record<string, unknown>
      ) => ({
        toPromise: async () => ({
          operation: {
            kind: 'mutation',
            context,
          } as Operation,
          data: { setEntityProperty: property },
          stale: false,
          hasNext: false,
        }),
      })
    );
    graphqlClientState.current = { mutation } as unknown as Client;
    let result!: ReturnType<typeof createGraphqlAddEntityPropertyMutation>;

    createRoot((rootDispose) => {
      dispose = rootDispose;
      result = createGraphqlAddEntityPropertyMutation();
    });

    await expect(
      result.mutateAsync({
        entityType: 'TASK',
        entityId: 'task-1',
        propertyDefinitionId: 'definition-1',
      })
    ).resolves.toMatchObject({
      data: { setEntityProperty: property },
    });
    expect(mutation).toHaveBeenCalledWith(
      expect.anything(),
      {
        input: {
          entityType: 'DOCUMENT',
          entityId: 'task-1',
          propertyDefinitionId: 'definition-1',
          value: null,
        },
      },
      {}
    );
  });

  it('sends a whole-day date as its UTC day with the writer zone only while whole days are on', async () => {
    const systemTimeZone = process.env.TZ;
    process.env.TZ = 'America/Los_Angeles';
    const sent: { value: unknown; timeZone?: string }[] = [];
    const exchange: Exchange = () => (operations) =>
      pipe(
        operations,
        filter((operation) => operation.kind === 'mutation'),
        mergeMap((operation) => {
          const input = operation.variables?.input;
          sent.push({ value: input?.value, timeZone: input?.timeZone });
          return fromValue<OperationResult>({
            operation,
            data: { setEntityProperty: { id: 'assignment-1' } },
            stale: false,
            hasNext: false,
          });
        })
      );
    graphqlClientState.current = createClient({
      url: 'http://test.invalid/graphql',
      exchanges: [exchange],
    });
    let save!: ReturnType<typeof createGraphqlBulkSaveEntityPropertiesMutation>;
    createRoot((rootDispose) => {
      dispose = rootDispose;
      save = createGraphqlBulkSaveEntityPropertiesMutation();
    });
    const saveDueDate = (value: Date) =>
      save.mutateAsync({
        properties: [
          {
            entityType: 'DOCUMENT',
            entityId: 'task-1',
            property: {
              id: 'due-date',
              displayName: 'Due date',
              valueType: 'DATE',
              isMultiSelect: false,
              isMetadata: false,
              isSystem: true,
              owner: { scope: 'user', user_id: 'macro|viewer@example.com' },
              createdAt: new Date(0),
              updatedAt: new Date(0),
            },
            apiValues: { valueType: 'DATE', value },
          },
        ],
      });

    try {
      const endOfDecember5 = new Date(2026, 11, 5, 23, 59, 59, 999);
      flags.wholeDays = false;
      await saveDueDate(endOfDecember5);
      flags.wholeDays = true;
      await saveDueDate(endOfDecember5);

      expect(sent).toEqual([
        { value: { date: '2026-12-06T07:59:59.999Z' } },
        {
          value: { date: '2026-12-05T00:00:00.000Z' },
          timeZone: 'America/Los_Angeles',
        },
      ]);
    } finally {
      process.env.TZ = systemTimeZone;
      flags.wholeDays = false;
    }
  });

  it('holds a save of a property until an add of it has been answered', async () => {
    const definition = {
      id: 'definition-1',
      displayName: 'Fruit',
      valueType: 'STRING' as const,
      isMultiSelect: false,
      isMetadata: false,
      isSystem: false,
      owner: { scope: 'user' as const, user_id: 'macro|viewer@example.com' },
      createdAt: new Date(0),
      updatedAt: new Date(0),
    };
    const sent: string[] = [];
    let answerAdd: () => void = () => {};
    const mutation = vi.fn(
      (
        _document: unknown,
        variables: { input: { propertyDefinitionId: string; value: unknown } },
        context: Record<string, unknown>
      ) => ({
        toPromise: () => {
          const { propertyDefinitionId, value } = variables.input;
          sent.push(`${propertyDefinitionId}:${JSON.stringify(value)}`);
          const result = {
            operation: { kind: 'mutation', context } as Operation,
            data: { setEntityProperty: { id: 'assignment-1' } },
            stale: false,
            hasNext: false,
          };
          if (value !== null) return Promise.resolve(result);
          return new Promise((resolve) => {
            answerAdd = () => resolve(result);
          });
        },
      })
    );
    graphqlClientState.current = { mutation } as unknown as Client;
    let add!: ReturnType<typeof createGraphqlAddEntityPropertyMutation>;
    let save!: ReturnType<typeof createGraphqlBulkSaveEntityPropertiesMutation>;
    createRoot((rootDispose) => {
      dispose = rootDispose;
      add = createGraphqlAddEntityPropertyMutation();
      save = createGraphqlBulkSaveEntityPropertiesMutation();
    });

    const adding = add.mutateAsync({
      entityType: 'TASK',
      entityId: 'task-1',
      propertyDefinitionId: 'definition-1',
    });
    const saving = save.mutateAsync({
      properties: [
        {
          entityType: 'DOCUMENT',
          entityId: 'task-1',
          property: definition,
          apiValues: { valueType: 'STRING', value: 'hello' },
        },
      ],
    });
    const savingOther = save.mutateAsync({
      properties: [
        {
          entityType: 'DOCUMENT',
          entityId: 'task-1',
          property: { ...definition, id: 'definition-2' },
          apiValues: { valueType: 'STRING', value: 'other' },
        },
      ],
    });
    await vi.waitFor(() => expect(sent).toHaveLength(2));
    expect(sent).toEqual([
      'definition-1:null',
      'definition-2:{"string":"other"}',
    ]);

    answerAdd();
    await Promise.all([adding, saving, savingOther]);
    expect(sent).toEqual([
      'definition-1:null',
      'definition-2:{"string":"other"}',
      'definition-1:{"string":"hello"}',
    ]);
  });

  it('holds a save for every unanswered add of its property', async () => {
    const answers: Array<() => void> = [];
    const sent: unknown[] = [];
    const mutation = vi.fn(
      (
        _document: unknown,
        variables: { input: { value: unknown } },
        context: Record<string, unknown>
      ) => ({
        toPromise: () => {
          const { value } = variables.input;
          sent.push(value);
          const result = {
            operation: { kind: 'mutation', context } as Operation,
            data: { setEntityProperty: { id: 'assignment-1' } },
            stale: false,
            hasNext: false,
          };
          if (value !== null) return Promise.resolve(result);
          return new Promise((resolve) => {
            answers.push(() => resolve(result));
          });
        },
      })
    );
    graphqlClientState.current = { mutation } as unknown as Client;
    let add!: ReturnType<typeof createGraphqlAddEntityPropertyMutation>;
    let save!: ReturnType<typeof createGraphqlBulkSaveEntityPropertiesMutation>;
    createRoot((rootDispose) => {
      dispose = rootDispose;
      add = createGraphqlAddEntityPropertyMutation();
      save = createGraphqlBulkSaveEntityPropertiesMutation();
    });
    const input = {
      entityType: 'TASK' as const,
      entityId: 'task-1',
      propertyDefinitionId: 'definition-1',
    };
    const adding = [add.mutateAsync(input), add.mutateAsync(input)];
    const saving = save.mutateAsync({
      properties: [
        {
          entityType: 'DOCUMENT',
          entityId: 'task-1',
          property: {
            id: 'definition-1',
            displayName: 'Fruit',
            valueType: 'STRING',
            isMultiSelect: false,
            isMetadata: false,
            isSystem: false,
            owner: { scope: 'user', user_id: 'macro|viewer@example.com' },
            createdAt: new Date(0),
            updatedAt: new Date(0),
          },
          apiValues: { valueType: 'STRING', value: 'hello' },
        },
      ],
    });
    await vi.waitFor(() => expect(answers).toHaveLength(2));

    answers[1]!();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(sent).toEqual([null, null]);

    answers[0]!();
    await Promise.all([...adding, saving]);
    expect(sent).toEqual([null, null, { string: 'hello' }]);
  });

  it('holds a save for an add that starts while the save is being prepared', async () => {
    makeSettlementHost();
    const reading = Promise.withResolvers<void>();
    const release = Promise.withResolvers<void>();
    const input = {
      initial: {
        groupBy: {
          field: 'PROPERTY' as const,
          propertyDefinitionId: 'priority',
        },
      },
    };
    onTestFinished(
      registerGraphqlSoupRevalidations(() => [
        { document: GroupSoupDocument, variables: { input } },
      ])
    );
    const readQuery = vi.fn(async () => {
      reading.resolve();
      await release.promise;
      return { kind: 'miss' as const };
    });
    graphqlClientState.host = {
      ...graphqlClientState.host,
      readQuery,
    } as unknown as CacheHost;
    let answerAdd: () => void = () => {};
    const sent: unknown[] = [];
    const mutation = vi.fn(
      (
        _document: unknown,
        variables: { input: { value: unknown } },
        context: Record<string, unknown>
      ) => ({
        toPromise: () => {
          const { value } = variables.input;
          sent.push(value);
          const result = {
            operation: { kind: 'mutation', context } as Operation,
            data: { setEntityProperty: { id: 'assignment-1' } },
            stale: false,
            hasNext: false,
          };
          if (value === null) {
            return new Promise((resolve) => {
              answerAdd = () => resolve(result);
            });
          }
          (context.normalizedCacheOptimisticEnqueued as () => void)();
          return Promise.resolve(result);
        },
      })
    );
    graphqlClientState.current = { mutation } as unknown as Client;
    let add!: ReturnType<typeof createGraphqlAddEntityPropertyMutation>;
    let save!: ReturnType<typeof createGraphqlBulkSaveEntityPropertiesMutation>;
    createRoot((rootDispose) => {
      dispose = rootDispose;
      add = createGraphqlAddEntityPropertyMutation();
      save = createGraphqlBulkSaveEntityPropertiesMutation();
    });

    const saving = save.mutateAsync({
      properties: [
        {
          entityType: 'TASK',
          entityId: 'task-3',
          property: {
            propertyId: 'assignment-task-3',
            propertyDefinitionId: 'priority',
            displayName: 'Priority',
            valueType: 'SELECT_STRING',
            value: ['low'],
            isMultiSelect: false,
          } as Property,
          apiValues: { valueType: 'SELECT_STRING', values: ['urgent'] },
        },
      ],
    });
    await reading.promise;
    const adding = add.mutateAsync({
      entityType: 'TASK',
      entityId: 'task-3',
      propertyDefinitionId: 'priority',
    });
    await vi.waitFor(() => expect(sent).toEqual([null]));

    release.resolve();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(sent).toEqual([null]);

    answerAdd();
    await Promise.all([adding, saving]);
    expect(sent).toEqual([null, { selectOption: 'urgent' }]);
  });

  it('sends a save when its add stays unanswered for too long', async () => {
    vi.useFakeTimers();
    const sent: unknown[] = [];
    const mutation = vi.fn(
      (
        _document: unknown,
        variables: { input: { value: unknown } },
        context: Record<string, unknown>
      ) => ({
        toPromise: () => {
          const { value } = variables.input;
          sent.push(value);
          if (value === null) return new Promise(() => {});
          return Promise.resolve({
            operation: { kind: 'mutation', context } as Operation,
            data: { setEntityProperty: { id: 'assignment-1' } },
            stale: false,
            hasNext: false,
          });
        },
      })
    );
    graphqlClientState.current = { mutation } as unknown as Client;
    let add!: ReturnType<typeof createGraphqlAddEntityPropertyMutation>;
    let save!: ReturnType<typeof createGraphqlBulkSaveEntityPropertiesMutation>;
    createRoot((rootDispose) => {
      dispose = rootDispose;
      add = createGraphqlAddEntityPropertyMutation();
      save = createGraphqlBulkSaveEntityPropertiesMutation();
    });
    fireAndForget(
      add.mutateAsync({
        entityType: 'TASK',
        entityId: 'task-2',
        propertyDefinitionId: 'definition-1',
      }),
      'entity-properties'
    );
    const saving = save.mutateAsync({
      properties: [
        {
          entityType: 'DOCUMENT',
          entityId: 'task-2',
          property: {
            id: 'definition-1',
            displayName: 'Fruit',
            valueType: 'STRING',
            isMultiSelect: false,
            isMetadata: false,
            isSystem: false,
            owner: { scope: 'user', user_id: 'macro|viewer@example.com' },
            createdAt: new Date(0),
            updatedAt: new Date(0),
          },
          apiValues: { valueType: 'STRING', value: 'hello' },
        },
      ],
    });

    await vi.advanceTimersByTimeAsync(29_000);
    expect(sent).toEqual([null]);
    await vi.advanceTimersByTimeAsync(2_000);
    await saving;
    expect(sent).toEqual([null, { string: 'hello' }]);
    vi.useRealTimers();
  });

  it('sends a save after an add of its property has failed', async () => {
    const sent: unknown[] = [];
    const mutation = vi.fn(
      (
        _document: unknown,
        variables: { input: { value: unknown } },
        context: Record<string, unknown>
      ) => ({
        toPromise: async () => {
          const { value } = variables.input;
          sent.push(value);
          if (value === null) throw new Error('offline');
          return {
            operation: { kind: 'mutation', context } as Operation,
            data: { setEntityProperty: { id: 'assignment-1' } },
            stale: false,
            hasNext: false,
          };
        },
      })
    );
    graphqlClientState.current = { mutation } as unknown as Client;
    let add!: ReturnType<typeof createGraphqlAddEntityPropertyMutation>;
    let save!: ReturnType<typeof createGraphqlBulkSaveEntityPropertiesMutation>;
    createRoot((rootDispose) => {
      dispose = rootDispose;
      add = createGraphqlAddEntityPropertyMutation();
      save = createGraphqlBulkSaveEntityPropertiesMutation();
    });

    const adding = add.mutateAsync({
      entityType: 'TASK',
      entityId: 'task-1',
      propertyDefinitionId: 'definition-1',
    });
    const saving = save.mutateAsync({
      properties: [
        {
          entityType: 'DOCUMENT',
          entityId: 'task-1',
          property: {
            id: 'definition-1',
            displayName: 'Fruit',
            valueType: 'STRING',
            isMultiSelect: false,
            isMetadata: false,
            isSystem: false,
            owner: { scope: 'user', user_id: 'macro|viewer@example.com' },
            createdAt: new Date(0),
            updatedAt: new Date(0),
          },
          apiValues: { valueType: 'STRING', value: 'hello' },
        },
      ],
    });

    await expect(adding).rejects.toThrow('offline');
    await saving;
    expect(sent).toEqual([null, { string: 'hello' }]);
  });

  it('retains the queued acknowledgement but waits for the replacement to commit', async () => {
    const settlements = makeSettlementHost();
    const property = {
      propertyId: 'assignment-1',
      propertyDefinitionId: 'definition-1',
      displayName: 'Status',
      valueType: 'STRING',
      isMultiSelect: false,
      isSystemProperty: false,
      isMetadata: false,
    } as Property;
    const mutation = vi.fn(
      (
        _document: unknown,
        _variables: unknown,
        context: Record<string, unknown>
      ) => ({
        toPromise: async () => ({
          operation: {
            kind: 'mutation',
            context,
          } as Operation,
          data: undefined,
          extensions: {
            normalizedCacheMutationDisposition: {
              kind: 'superseded',
              transactionId: 'transaction-1',
              replacementTransactionId: 'transaction-2',
            },
          },
          stale: false,
          hasNext: false,
        }),
      })
    );
    graphqlClientState.current = { mutation } as unknown as Client;
    let result!: ReturnType<
      typeof createGraphqlBulkSaveEntityPropertiesMutation
    >;

    createRoot((rootDispose) => {
      dispose = rootDispose;
      result = createGraphqlBulkSaveEntityPropertiesMutation();
    });

    const pending = result.mutateAsync({
      properties: [
        {
          entityType: 'DOCUMENT',
          entityId: 'document-1',
          property,
          apiValues: { valueType: 'STRING', value: 'doing' },
        },
      ],
    });
    await vi.waitFor(() => expect(mutation).toHaveBeenCalledOnce());
    expect(result.isPending).toBe(true);
    settlements.emit({ transactionId: 'transaction-2', status: 'committed' });
    await expect(pending).resolves.toMatchObject({
      data: {
        setEntityProperty: expect.objectContaining({ id: 'assignment-1' }),
      },
      extensions: {
        normalizedCacheMutationDisposition: {
          kind: 'superseded',
          transactionId: 'transaction-1',
          replacementTransactionId: 'transaction-2',
        },
      },
    });
    expect(mutation).toHaveBeenCalledWith(
      expect.anything(),
      {
        input: {
          entityType: 'DOCUMENT',
          entityId: 'document-1',
          propertyDefinitionId: 'definition-1',
          value: { string: 'doing' },
        },
      },
      expect.objectContaining({
        normalizedCacheOptimistic: expect.objectContaining({
          optimisticResponse: {
            setEntityProperty: expect.objectContaining({ id: 'assignment-1' }),
          },
        }),
      })
    );
  });
});

describe('createGraphqlBulkSaveEntityPropertiesMutation', () => {
  let dispose: (() => void) | undefined;

  afterEach(() => dispose?.());

  it('never reports a save that throws before it is queued as accepted', async () => {
    const mutation = vi.fn();
    graphqlClientState.current = { mutation } as unknown as Client;
    const save = createRoot((rootDispose) => {
      dispose = rootDispose;
      return createGraphqlBulkSaveEntityPropertiesMutation();
    });
    const onAccepted = vi.fn();

    await expect(
      save.mutateAsync({
        properties: [
          {
            entityId: 'event',
            entityType: 'CALENDAR_EVENT',
            property: {
              propertyId: 'assignment',
              propertyDefinitionId: 'priority',
              displayName: 'Priority',
              valueType: 'SELECT_STRING',
              isMultiSelect: false,
            } as Property,
            apiValues: { valueType: 'SELECT_STRING', values: ['urgent'] },
          },
        ],
        onAccepted,
      })
    ).rejects.toThrow('calendar events do not support properties');

    expect(mutation).not.toHaveBeenCalled();
    expect(onAccepted).not.toHaveBeenCalled();
  });

  it('preserves the caller trace through asynchronous optimistic property preparation', async () => {
    const parents: Array<TraceContext | undefined> = [];
    const trace: TraceContext = { run: (work) => work() };
    const exchange: Exchange = () => (operations$) =>
      pipe(
        operations$,
        filter((operation) => operation.kind === 'mutation'),
        mergeMap((operation) => {
          parents.push(operation.context[TRACE_PARENT_CONTEXT_KEY]);
          return fromValue({
            operation,
            data: { setEntityProperty: { id: 'assignment' } },
            stale: false,
            hasNext: false,
          });
        })
      );
    graphqlClientState.current = createClient({
      url: 'https://example.test/graphql',
      exchanges: [exchange],
    });
    const save = createRoot((rootDispose) => {
      dispose = rootDispose;
      return createGraphqlBulkSaveEntityPropertiesMutation();
    });
    await save.mutateAsync(
      {
        properties: [
          {
            entityId: 'task-1',
            entityType: 'TASK',
            property: buildDueDateDefaultProperty(),
            apiValues: {
              valueType: 'DATE',
              value: new Date('2030-01-03T19:30:00Z'),
              hasTime: true,
            },
          },
        ],
      },
      { context: { [TRACE_PARENT_CONTEXT_KEY]: trace } }
    );
    expect(parents).toEqual([trace]);
    expect(save.isPending).toBe(false);
  });

  it('installs every bulk layer before the first HTTP result, while retaining enqueue order', async () => {
    const onCommitted = vi.fn();
    const onAccepted = vi.fn();
    const acknowledgements: Array<() => void> = [];
    const responses: Array<() => void> = [];
    const mutation = vi.fn(
      (
        _document: unknown,
        _variables: unknown,
        context: Record<string, unknown>
      ) => ({
        toPromise: () =>
          new Promise((resolve) => {
            acknowledgements.push(
              context.normalizedCacheOptimisticEnqueued as () => void
            );
            responses.push(() =>
              resolve({
                operation: { kind: 'mutation', context },
                data: { setEntityProperty: { id: 'assignment' } },
                stale: false,
                hasNext: false,
              })
            );
          }),
      })
    );
    graphqlClientState.current = { mutation } as unknown as Client;
    const save = createRoot((rootDispose) => {
      dispose = rootDispose;
      return createGraphqlBulkSaveEntityPropertiesMutation({ onCommitted });
    });
    const property = {
      propertyId: 'assignment',
      propertyDefinitionId: 'priority',
      displayName: 'Priority',
      valueType: 'SELECT_STRING',
      isMultiSelect: false,
    } as Property;
    const pending = save.mutateAsync({
      properties: ['task-1', 'task-2'].map((entityId) => ({
        entityId,
        entityType: 'TASK',
        property,
        apiValues: { valueType: 'SELECT_STRING', values: ['urgent'] },
      })),
      onAccepted,
    });
    await vi.waitFor(() => expect(mutation).toHaveBeenCalledTimes(1));
    // Preparing the next relation recipe must wait for cache installation.
    expect(onCommitted).not.toHaveBeenCalled();
    acknowledgements[0]();
    await vi.waitFor(() => expect(mutation).toHaveBeenCalledTimes(2));
    expect(onCommitted).not.toHaveBeenCalled();
    expect(onAccepted).not.toHaveBeenCalled();
    acknowledgements[1]();
    // Accepted once every save is installed, before any HTTP result.
    await vi.waitFor(() => expect(onAccepted).toHaveBeenCalledOnce());
    expect(save.isPending).toBe(true);
    responses[1]();
    await vi.waitFor(() => expect(onCommitted).toHaveBeenCalledTimes(1));
    expect(save.isPending).toBe(true);
    responses[0]();
    await pending;
    expect(onCommitted).toHaveBeenCalledTimes(2);
    expect(save.isPending).toBe(false);
  });

  it.each(['TASK', 'THREAD'] as const)(
    'prepares a bulk grouped %s edit once per active page while retaining its authoring epoch',
    async (entityType) => {
      makeSettlementHost();
      const typename =
        entityType === 'THREAD'
          ? 'GraphqlSoupEmailThread'
          : 'GraphqlSoupDocument';
      const authorizationEpoch = cacheSessionGeneration.capture();
      const reading = Promise.withResolvers<void>();
      const release = Promise.withResolvers<void>();
      const input = {
        initial: {
          groupBy: {
            field: 'PROPERTY' as const,
            propertyDefinitionId: 'priority',
          },
        },
      };
      onTestFinished(
        registerGraphqlSoupRevalidations(() => [
          { document: GroupSoupDocument, variables: { input } },
          { document: GroupSoupDocument, variables: { input } },
        ])
      );
      const readQuery = vi.fn(async () => {
        reading.resolve();
        await release.promise;
        return {
          kind: 'hit' as const,
          data: {
            user: {
              groupSoup: {
                bins: [
                  {
                    key: 'low',
                    totalCount: 2,
                    nextCursor: null,
                    items: ['task-1', 'task-2'].map((id) => ({
                      __typename: typename,
                      id,
                    })),
                  },
                ],
              },
            },
          },
        };
      });
      const inspect = vi.fn(async () => {
        throw new Error('query inspection variant count 129 exceeds limit 128');
      });
      graphqlClientState.host = {
        ...graphqlClientState.host,
        readQuery,
        inspectQuery: inspect,
        inspectQueryVariants: inspect,
        readRecordsByKeys: vi.fn(async ({ keys }: { keys: string[] }) => ({
          revision: '0',
          records: keys.map((recordKey) => ({
            recordKey,
            record: {
              __typename: typename,
              id: recordKey.slice(recordKey.indexOf(':') + 1),
              properties: [],
            },
          })),
        })),
      } as unknown as CacheHost;
      const mutation = vi.fn(
        (
          _document: unknown,
          _variables: unknown,
          context: Record<string, unknown>
        ) => ({
          toPromise: async () => {
            (context.normalizedCacheOptimisticEnqueued as () => void)();
            return {
              operation: { kind: 'mutation', context },
              data: { setEntityProperty: { id: 'assignment' } },
              stale: false,
              hasNext: false,
            };
          },
        })
      );
      graphqlClientState.current = { mutation } as unknown as Client;
      const save = createRoot((rootDispose) => {
        dispose = rootDispose;
        return createGraphqlBulkSaveEntityPropertiesMutation();
      });
      const pending = save.mutateAsync({
        properties: ['task-1', 'task-2'].map((entityId) => ({
          entityId,
          entityType,
          property: {
            propertyId: `assignment-${entityId}`,
            propertyDefinitionId: 'priority',
            displayName: 'Priority',
            valueType: 'SELECT_STRING',
            value: ['low'],
            isMultiSelect: false,
          } as Property,
          apiValues: { valueType: 'SELECT_STRING', values: ['urgent'] },
        })),
      });
      await reading.promise;
      if (entityType === 'THREAD') {
        await cacheSessionGeneration.transition(async () => {});
      }
      release.resolve();
      await pending;
      expect(inspect).not.toHaveBeenCalled();
      expect(readQuery).toHaveBeenCalledOnce();
      expect(mutation).toHaveBeenCalledTimes(2);
      for (const [index, call] of mutation.mock.calls.entries()) {
        expect(call[2]).toMatchObject({
          normalizedCacheOptimistic: {
            authorizationEpoch,
            linkPatches: [
              {
                recordRoot: {
                  entityKey: `${typename}:task-${index + 1}`,
                },
                operation: {
                  kind: 'upsertByField',
                  entityKey: `GraphqlProperty:assignment-task-${index + 1}`,
                  whereField: 'propertyDefinitionId',
                  equals: 'priority',
                },
              },
              {
                operation: {
                  kind: 'removeEmbeddedLink',
                  entityKey: `${typename}:task-${index + 1}`,
                },
              },
              {
                operation: {
                  kind: 'upsertEmbeddedLink',
                  entityKey: `${typename}:task-${index + 1}`,
                },
              },
            ],
            revalidations: [
              {
                operationName: 'EntityProperties',
                onlyOnLinkFailure: true,
              },
              {
                operationName: 'GroupSoupMembership',
                variablesJson: JSON.stringify({ input }),
              },
            ],
          },
        });
      }
    }
  );

  it.each(['committed', 'permanently-failed'] as const)(
    'waits for later queued saves and reports their %s settlement',
    async (status) => {
      const settlements = makeSettlementHost();
      const onCommitted = vi.fn();
      const onSuccess = vi.fn();
      const onError = vi.fn();
      const onSettled = vi.fn();
      let resolveFirst!: () => void;
      let submitted = 0;
      const mutation = vi.fn(
        (
          _document: unknown,
          _variables: unknown,
          context: Record<string, unknown>
        ) => ({
          toPromise: async () => {
            const index = submitted++;
            (context.normalizedCacheOptimisticEnqueued as () => void)();
            if (index === 0) {
              await new Promise<void>((resolve) => {
                resolveFirst = resolve;
              });
            }
            return {
              operation: { kind: 'mutation', context } as Operation,
              data: { setEntityProperty: { id: `assignment-${index}` } },
              extensions: {
                normalizedCacheMutationDisposition:
                  index === 0
                    ? { kind: 'committed', transactionId: 'first' }
                    : { kind: 'queued', transactionId: 'second' },
              },
              stale: false,
              hasNext: false,
            };
          },
        })
      );
      graphqlClientState.current = { mutation } as unknown as Client;
      const save = createRoot((rootDispose) => {
        dispose = rootDispose;
        return createGraphqlBulkSaveEntityPropertiesMutation({
          onCommitted,
          onSuccess,
          onError,
          onSettled,
        });
      });
      const property = {
        propertyId: 'assignment',
        propertyDefinitionId: 'priority',
        displayName: 'Priority',
        valueType: 'SELECT_STRING',
        isMultiSelect: false,
      } as Property;
      const pending = save.mutateAsync({
        properties: ['task-1', 'task-2'].map((entityId) => ({
          entityId,
          entityType: 'TASK',
          property,
          apiValues: { valueType: 'SELECT_STRING', values: ['urgent'] },
        })),
      });
      await vi.waitFor(() => expect(mutation).toHaveBeenCalledTimes(2));
      resolveFirst();
      await vi.waitFor(() => expect(onCommitted).toHaveBeenCalledOnce());
      expect(save.isPending).toBe(true);
      expect(onSuccess).not.toHaveBeenCalled();
      expect(onSettled).not.toHaveBeenCalled();
      settlements.emit(
        status === 'committed'
          ? { transactionId: 'second', status }
          : {
              transactionId: 'second',
              status,
              error: 'Second property rejected',
            }
      );
      const result = await pending;
      expect(save.isPending).toBe(false);
      if (status === 'committed') {
        expect(result.error).toBeUndefined();
        expect(onCommitted).toHaveBeenCalledTimes(2);
        expect(onCommitted).toHaveBeenLastCalledWith(
          expect.objectContaining({ entityId: 'task-2' }),
          { kind: 'committed' }
        );
        expect(onSuccess).toHaveBeenCalledOnce();
        expect(onError).not.toHaveBeenCalled();
      } else {
        expect(result.error?.message).toContain('Second property rejected');
        expect(onCommitted).toHaveBeenCalledOnce();
        expect(onSuccess).not.toHaveBeenCalled();
        expect(onError).toHaveBeenCalledOnce();
      }
      expect(onSettled).toHaveBeenCalledOnce();
      expect(settlements.unsubscribe).toHaveBeenCalledOnce();
      expect(settlements.unsubscribeGeneration).toHaveBeenCalledOnce();
    }
  );

  it('saves an uncached task property without a strict parent patch', async () => {
    makeSettlementHost();
    graphqlClientState.host = {
      ...graphqlClientState.host,
      inspectQuery: vi.fn(async () => {
        throw new Error('query inspection variant count 129 exceeds limit 128');
      }),
      inspectQueryVariants: vi.fn(async () => []),
    } as unknown as CacheHost;
    const mutation = vi.fn(
      (
        _document: unknown,
        _variables: unknown,
        context: Record<string, unknown>
      ) => ({
        toPromise: async () => ({
          operation: { kind: 'mutation', context },
          data: { setEntityProperty: { id: 'server-assignment' } },
          stale: false,
          hasNext: false,
        }),
      })
    );
    graphqlClientState.current = { mutation } as unknown as Client;
    const save = createRoot((rootDispose) => {
      dispose = rootDispose;
      return createGraphqlBulkSaveEntityPropertiesMutation();
    });
    try {
      await save.mutateAsync({
        properties: [
          {
            entityType: 'TASK',
            entityId: 'task-1',
            property: {
              propertyId: 'pending:priority',
              propertyDefinitionId: 'priority',
              displayName: 'Priority',
              valueType: 'SELECT_STRING',
              isMultiSelect: false,
              value: null,
            } as Property,
            apiValues: { valueType: 'SELECT_STRING', values: ['urgent'] },
          },
        ],
      });
      expect(mutation).toHaveBeenCalledWith(
        expect.anything(),
        expect.anything(),
        expect.objectContaining({
          normalizedCacheOptimistic: expect.objectContaining({
            optimisticResponse: {
              setEntityProperty: expect.objectContaining({
                id: 'optimistic-property:DOCUMENT:task-1:priority',
                value: {
                  __typename: 'GraphqlSelectOptionPropertyValue',
                  optionIds: ['urgent'],
                  selectedOptions: null,
                },
              }),
            },
            revalidations: [
              expect.objectContaining({
                operationName: 'EntityProperties',
                variablesJson: JSON.stringify({
                  input: buildEntityPropertiesInput('TASK', 'task-1'),
                }),
              }),
            ],
            linkPatches: [],
          }),
        })
      );
      expect(graphqlClientState.host.inspectQuery).not.toHaveBeenCalled();
    } finally {
      graphqlClientState.host = undefined;
    }
  });

  it('runs bulk side effects through mutation callbacks', async () => {
    const events: string[] = [];
    const property = {
      propertyId: 'assignment-1',
      propertyDefinitionId: 'definition-1',
      displayName: 'Status',
      valueType: 'STRING',
      isMultiSelect: false,
      isSystemProperty: false,
      isMetadata: false,
    } as Property;
    const mutation = vi.fn(
      (
        _document: unknown,
        _variables: unknown,
        context: Record<string, unknown>
      ) => ({
        toPromise: async () => ({
          operation: { kind: 'mutation', context } as Operation,
          data: { setEntityProperty: { id: 'assignment-1' } },
          stale: false,
          hasNext: false,
        }),
      })
    );
    graphqlClientState.current = { mutation } as unknown as Client;
    let result!: ReturnType<
      typeof createGraphqlBulkSaveEntityPropertiesMutation<{ source: string }>
    >;

    createRoot((rootDispose) => {
      dispose = rootDispose;
      result = createGraphqlBulkSaveEntityPropertiesMutation({
        onMutate: () => {
          events.push('mutate');
          return { source: 'test' };
        },
        onCommitted: () => {
          events.push('committed');
        },
        onSuccess: (_input, context) => {
          events.push(`success:${context?.source}`);
        },
        onSettled: (error, _input, context) => {
          events.push(`settled:${error?.message ?? context?.source}`);
        },
      });
    });

    await result.mutateAsync({
      properties: [
        {
          entityType: 'DOCUMENT',
          entityId: 'document-1',
          property,
          apiValues: { valueType: 'STRING', value: 'doing' },
        },
      ],
    });

    expect(events).toEqual([
      'mutate',
      'committed',
      'success:test',
      'settled:test',
    ]);
  });

  it('saves values requested by an editor that has already closed', async () => {
    const onSettled = vi.fn();
    const mutation = vi.fn(
      (
        _document: unknown,
        _variables: unknown,
        context: Record<string, unknown>
      ) => ({
        toPromise: async () => ({
          operation: { kind: 'mutation', context } as Operation,
          data: { setEntityProperty: { id: 'assignment-1' } },
          stale: false,
          hasNext: false,
        }),
      })
    );
    graphqlClientState.current = { mutation } as unknown as Client;
    let save!: ReturnType<typeof createGraphqlBulkSaveEntityPropertiesMutation>;
    // The project picker closes before its save settles, taking the owner of
    // these mutations with it.
    createRoot((rootDispose) => {
      save = createGraphqlBulkSaveEntityPropertiesMutation({ onSettled });
      rootDispose();
    });

    const result = await save.mutateAsync({
      properties: [
        {
          entityType: 'TASK',
          entityId: 'task-1',
          property: {
            propertyId: 'assignment-1',
            propertyDefinitionId: 'project',
            displayName: 'Project',
            valueType: 'ENTITY',
            isMultiSelect: false,
          } as Property,
          apiValues: {
            valueType: 'ENTITY',
            refs: [{ entity_id: 'project-1', entity_type: 'INITIATIVE' }],
          },
        },
      ],
    });

    expect(result.error).toBeUndefined();
    expect(mutation).toHaveBeenCalledWith(
      expect.anything(),
      {
        input: {
          entityType: 'DOCUMENT',
          entityId: 'task-1',
          propertyDefinitionId: 'project',
          value: {
            entityReference: {
              entityId: 'project-1',
              entityType: 'INITIATIVE',
              specificMessageId: null,
            },
          },
        },
      },
      expect.anything()
    );
    expect(onSettled).toHaveBeenCalledOnce();
  });
});

describe('createGraphqlEntityPropertiesQuery', () => {
  let dispose: (() => void) | undefined;

  beforeEach(() => {
    vi.clearAllMocks();
    graphqlClientState.current = undefined;
    mapGraphqlPropertiesMock.mockReturnValue([]);
  });

  afterEach(() => dispose?.());

  it('owns the live operation and refetches it network-only', async () => {
    const { requests } = makeControlledClient();
    const [entityType] = createSignal<EntityType>('DOCUMENT');
    const [entityId] = createSignal('entity-1');
    const [enabled] = createSignal(true);
    let query!: ReturnType<typeof createGraphqlEntityPropertiesQuery>;

    createRoot((rootDispose) => {
      dispose = rootDispose;
      query = createGraphqlEntityPropertiesQuery({
        entityType,
        entityId,
        enabled,
      });
    });

    await vi.waitFor(() => expect(requests).toHaveLength(1));
    expect(requests[0]?.operation.context.requestPolicy).toBe(
      'cache-and-network'
    );
    requests[0]?.next({ data: EMPTY_DATA });
    await vi.waitFor(() => expect(query.result.data).toEqual([]));

    const refetch = query.refetch();
    await vi.waitFor(() => expect(requests).toHaveLength(2));
    expect(requests[1]?.operation.context.requestPolicy).toBe('network-only');
    requests[1]?.next({ data: EMPTY_DATA });
    await refetch;
  });

  it('loads initiative properties through Soup and clears prior values on navigation', async () => {
    const { requests } = makeControlledClient();
    const [entityId, setEntityId] = createSignal('initiative-1');
    let query!: ReturnType<typeof createGraphqlEntityPropertiesQuery>;
    createRoot((rootDispose) => {
      dispose = rootDispose;
      query = createGraphqlEntityPropertiesQuery({
        entityType: () => 'INITIATIVE',
        entityId,
        enabled: () => true,
      });
    });
    await vi.waitFor(() => expect(requests).toHaveLength(1));
    expect(query.isEnabled()).toBe(true);
    expect(requests[0].operation.variables).toEqual({
      input: buildEntityPropertiesInput('INITIATIVE', 'initiative-1'),
    });
    requests[0].next({
      data: {
        user: {
          soupEntity: {
            __typename: 'GraphqlSoupInitiative',
            id: 'initiative-1',
            properties: [],
          },
        },
      },
    });
    await vi.waitFor(() => expect(query.result.data).toEqual([]));
    setEntityId('initiative-2');
    await vi.waitFor(() => expect(requests).toHaveLength(2));
    expect(requests[1].operation.variables).toEqual({
      input: buildEntityPropertiesInput('INITIATIVE', 'initiative-2'),
    });
    expect(query.result.data).toBeUndefined();
    requests[1].next({
      data: {
        user: {
          soupEntity: {
            __typename: 'GraphqlSoupInitiative',
            id: 'initiative-2',
            properties: [],
          },
        },
      },
    });
    await vi.waitFor(() => expect(query.result.data).toEqual([]));
  });

  it('refreshes the mounted project sidebar when a first property value is attached without a normalized cache', async () => {
    const { requests } = makeControlledClient();
    let query!: ReturnType<typeof createGraphqlEntityPropertiesQuery>;
    createRoot((rootDispose) => {
      dispose = rootDispose;
      query = createGraphqlEntityPropertiesQuery({
        entityType: () => 'INITIATIVE',
        entityId: () => 'initiative-1',
        enabled: () => true,
      });
    });
    await vi.waitFor(() => expect(requests).toHaveLength(1));
    const data = {
      user: {
        soupEntity: {
          __typename: 'GraphqlSoupInitiative',
          id: 'initiative-1',
          properties: [],
        },
      },
    };
    requests[0].next({ data });
    await vi.waitFor(() => expect(query.result.data).toEqual([]));
    const property: SoupProperty = {
      id: 'assignment-1',
      definition: {
        id: 'definition-1',
        display_name: 'Status',
        data_type: 'STRING',
        is_multi_select: false,
        is_system: false,
        is_metadata: false,
        specific_entity_type: null,
        owner: { scope: 'system' },
        created_at: '',
        updated_at: '',
      },
      value: { type: 'String', value: 'In progress' },
    };
    mapGraphqlPropertiesMock.mockReturnValue([property]);
    const refresh = refetchGraphqlInitiativeProperties('initiative-1');
    await vi.waitFor(() => expect(requests).toHaveLength(2));
    expect(requests[1].operation.context.requestPolicy).toBe('network-only');
    // HTTP returns a new snapshot; reusing the prior object would advertise
    // unchanged data to the live query selector despite changing the mapper.
    requests[1].next({ data: structuredClone(data) });
    await refresh;
    await vi.waitFor(() =>
      expect(query.result.data?.[0].value).toBe('In progress')
    );
  });

  it('does not start an operation for unsupported entity types', () => {
    const { requests } = makeControlledClient();
    const [entityType] = createSignal<EntityType>('USER');
    const [entityId] = createSignal('user-1');
    const [enabled] = createSignal(true);

    createRoot((rootDispose) => {
      dispose = rootDispose;
      const query = createGraphqlEntityPropertiesQuery({
        entityType,
        entityId,
        enabled,
      });
      expect(query.isEnabled()).toBe(false);
    });

    expect(requests).toHaveLength(0);
  });
});

describe('dependency denial diagnosis', () => {
  it('names only a fresh visible view-only endpoint and omits hidden endpoints', async () => {
    const { requests } = makeControlledClient();
    const pending = readUneditableDependencyTask(
      ['primary', 'view-only', 'hidden'],
      cacheSessionGeneration.capture()
    );
    await vi.waitFor(() => expect(requests).toHaveLength(1));
    expect(requests[0].operation.context.requestPolicy).toBe('network-only');
    expect(requests[0].operation.variables?.input.initial.limit).toBe(3);
    requests[0].next({
      data: {
        user: {
          id: 'viewer',
          soup: {
            items: [
              {
                __typename: 'GraphqlSoupDocument',
                id: 'primary',
                documentName: 'Editable task',
                viewerPermission: {
                  __typename: 'GraphqlAccessLevelPermission',
                  accessLevel: 'OWNER',
                },
              },
              {
                __typename: 'GraphqlSoupDocument',
                id: 'view-only',
                documentName: 'Read-only task',
                viewerPermission: {
                  __typename: 'GraphqlAccessLevelPermission',
                  accessLevel: 'VIEW',
                },
              },
            ],
          },
        },
      },
    });
    await expect(pending).resolves.toBe('Read-only task');
  });

  it('keeps diagnosis batches bounded and continues past editable endpoints', async () => {
    const { requests } = makeControlledClient();
    const ids = Array.from({ length: 33 }, (_, i) => `task-${i}`);
    const pending = readUneditableDependencyTask(
      ids,
      cacheSessionGeneration.capture()
    );
    await vi.waitFor(() => expect(requests).toHaveLength(1));
    expect(requests[0].operation.variables?.input.initial.limit).toBe(32);
    requests[0].next({ data: { user: { id: 'viewer', soup: { items: [] } } } });
    await vi.waitFor(() => expect(requests).toHaveLength(2));
    expect(requests[1].operation.variables?.input.initial.limit).toBe(1);
    requests[1].next({
      data: {
        user: {
          id: 'viewer',
          soup: {
            items: [
              {
                __typename: 'GraphqlSoupDocument',
                id: 'task-32',
                displayName: 'Unavailable for editing',
                viewerPermission: {
                  __typename: 'GraphqlAccessLevelPermission',
                  accessLevel: 'VIEW',
                },
              },
            ],
          },
        },
      },
    });
    await expect(pending).resolves.toBe('Unavailable for editing');
  });

  it('discards a visible name when its authorization generation changes during diagnosis', async () => {
    const current = vi
      .spyOn(cacheSessionGeneration, 'isCurrent')
      .mockReturnValueOnce(true)
      .mockReturnValueOnce(false);
    onTestFinished(() => current.mockRestore());
    const { requests } = makeControlledClient(false);
    const pending = readUneditableDependencyTask(
      ['task'],
      cacheSessionGeneration.capture()
    );
    await vi.waitFor(() => expect(requests).toHaveLength(1));
    requests[0].next({
      data: {
        user: {
          id: 'viewer',
          soup: {
            items: [
              {
                __typename: 'GraphqlSoupDocument',
                id: 'task',
                documentName: 'Revoked name',
                viewerPermission: {
                  __typename: 'GraphqlAccessLevelPermission',
                  accessLevel: 'VIEW',
                },
              },
            ],
          },
        },
      },
    });
    await expect(pending).resolves.toBeUndefined();
  });
});

it('bounds failure diagnosis for historical oversized reference sets', async () => {
  const { requests } = makeControlledClient();
  const pending = readUneditableDependencyTask(
    Array.from({ length: 1025 }, (_, index) => `task-${index}`),
    cacheSessionGeneration.capture()
  );
  for (let batch = 0; batch < 32; batch++) {
    await vi.waitFor(() => expect(requests).toHaveLength(batch + 1));
    requests[batch].next({
      data: { user: { id: 'viewer', soup: { items: [] } } },
    });
  }
  await expect(pending).resolves.toBeUndefined();
  expect(requests).toHaveLength(32);
});
it('sends a date with its time of day as dateWithTime and a whole day as date', () => {
  expect(
    toGraphqlSetPropertyValue({
      type: 'date',
      value: '2026-11-26T19:00:00.000Z',
      has_time: true,
    })
  ).toEqual({ dateWithTime: '2026-11-26T19:00:00.000Z' });
  expect(
    toGraphqlSetPropertyValue({
      type: 'date',
      value: '2026-11-26T05:00:00.000Z',
    })
  ).toEqual({ date: '2026-11-26T05:00:00.000Z' });
});

import { TRACE_PARENT_CONTEXT_KEY } from '@app/lib/urql-solid/trace-parent-exchange';
