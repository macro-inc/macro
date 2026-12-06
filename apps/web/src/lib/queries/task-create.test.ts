import { TRACE_PARENT_CONTEXT_KEY } from '@app/lib/urql-solid/trace-parent-exchange';
import { type Span, Telemetry } from '@macro-inc/observability';
import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '@property/constants';
import { GroupSoupDocument } from '@service-storage/graphql/generated/graphql';
import { CombinedError } from '@urql/core';
import { v4 as uuidv4, v7 as uuidv7, validate, version } from 'uuid';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const mock = vi.hoisted(() => ({
  execute: vi.fn(),
  disposition: vi.fn(),
  readRecords: vi.fn(),
  refetch: vi.fn(),
  waitForCommit: vi.fn(),
  dispose: vi.fn(),
  cacheHost: { current: {} as unknown },
  unmaintained: [] as { document: unknown; variables: unknown }[],
  active: [] as { document: unknown; variables: unknown }[],
}));

vi.mock('@graphql-cache/exchange/optimistic', async (importOriginal) => ({
  ...(await importOriginal<
    typeof import('@graphql-cache/exchange/optimistic')
  >()),
  optimisticMutationContext: (data: unknown, options: unknown) => ({
    data,
    options,
  }),
}));
vi.mock('@graphql-cache/index', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@graphql-cache/index')>()),
  optimisticMutationDispositionOf: mock.disposition,
  readRecordsByKeys: mock.readRecords,
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: () => ({ mutation: mock.execute }),
  getGraphqlSoupCacheHost: () => mock.cacheHost.current,
  graphqlSoupSessionActive: () => true,
}));
vi.mock(
  './properties/graphql/mutation-settlements',
  async (importOriginal) => ({
    ...(await importOriginal<
      typeof import('./properties/graphql/mutation-settlements')
    >()),
    observePropertyMutationSettlements: () => ({
      waitForCommit: mock.waitForCommit,
      dispose: mock.dispose,
    }),
  })
);
vi.mock('./auth/cached-user-id', () => ({ cachedUserId: () => 'owner' }));
vi.mock('./soup/cache', () => ({ refetchSoupEntity: mock.refetch }));
vi.mock('./soup/graphql/active-queries', () => ({
  getActiveGraphqlSoupRevalidations: () => mock.active,
  getUnmaintainedGraphqlSoupRevalidations: () => mock.unmaintained,
}));

import { QueuedMutationFailed } from './properties/graphql/mutation-settlements';
import {
  createTask,
  groupedTaskLinks,
  inputCanIncludeTasks,
  type NewTask,
  optimisticTaskRecord,
  taskCreateId,
  taskCreateIdFor,
  taskListExcludes,
} from './task-create';

const ID = uuidv7();
const TRACEPARENT = '00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01';

const task = (overrides: Partial<NewTask> = {}): NewTask => ({
  id: ID,
  title: 'Ship it',
  content: 'Details',
  properties: [
    {
      definitionId: SYSTEM_PROPERTY_IDS.PROJECT,
      value: {
        valueType: 'ENTITY',
        refs: [{ entity_type: 'INITIATIVE', entity_id: 'project' }],
      },
      input: {
        entityReference: { entityId: 'project', entityType: 'INITIATIVE' },
      },
      definition: undefined,
    },
  ],
  ...overrides,
});

function answer(result: object, disposition?: object) {
  mock.execute.mockReturnValue({ toPromise: async () => result });
  mock.disposition.mockReturnValue(disposition);
}

beforeEach(() => {
  vi.clearAllMocks();
  mock.cacheHost.current = {};
});

describe('taskCreateId', () => {
  it('keeps a UUIDv7 and replaces anything else', () => {
    expect(taskCreateId(ID)).toBe(ID);
    const legacy = uuidv4();
    const replaced = taskCreateId(legacy);
    expect(replaced).not.toBe(legacy);
    expect(taskCreateId(replaced)).toBe(replaced);
    expect(taskCreateId(undefined)).not.toBe(taskCreateId(undefined));
  });
});

describe('taskCreateIdFor', () => {
  it('gives a send the same UUIDv7 every time, and an edited send another', async () => {
    const first = await taskCreateIdFor(ID, '["Ship it"]');
    expect(validate(first) && version(first)).toBe(7);
    expect(first.slice(0, 13)).toBe(ID.slice(0, 13));
    expect(await taskCreateIdFor(ID, '["Ship it"]')).toBe(first);
    expect(await taskCreateIdFor(ID, '["Ship it now"]')).not.toBe(first);
    expect(await taskCreateIdFor(uuidv7(), '["Ship it"]')).not.toBe(first);
  });
  it('gives a submission that is not a UUIDv7 a new id', async () => {
    const legacy = uuidv4();
    const id = await taskCreateIdFor(legacy, '["Ship it"]');
    expect(validate(id) && version(id)).toBe(7);
    expect(await taskCreateIdFor(legacy, '["Ship it"]')).not.toBe(id);
  });
});

describe('optimisticTaskRecord', () => {
  it('is completed when created with Completed status', () => {
    const record = optimisticTaskRecord(
      task({
        properties: [
          {
            definitionId: SYSTEM_PROPERTY_IDS.STATUS,
            value: {
              valueType: 'SELECT_STRING',
              values: [PROPERTY_OPTION_IDS.STATUS.COMPLETED],
            },
            input: { selectOption: PROPERTY_OPTION_IDS.STATUS.COMPLETED },
            definition: undefined,
          },
        ],
      }),
      'owner',
      new Date(0)
    );
    expect(record.subType).toEqual({
      __typename: 'GraphqlTaskSubType',
      isCompleted: true,
    });
  });

  it('is the task under the client id, Not started unless set', () => {
    const record = optimisticTaskRecord(task(), 'owner', new Date(0));
    expect(record).toMatchObject({
      __typename: 'GraphqlSoupDocument',
      id: ID,
      ownerId: 'owner',
      displayName: 'Ship it',
      subType: { isCompleted: false },
    });
    expect(
      record.properties.map((property) => [
        property.propertyDefinitionId,
        property.value,
      ])
    ).toEqual([
      [
        SYSTEM_PROPERTY_IDS.PROJECT,
        {
          __typename: 'GraphqlEntityReferencePropertyValue',
          references: [
            {
              entityId: 'project',
              entityType: 'INITIATIVE',
              specificMessageId: null,
            },
          ],
        },
      ],
      [
        SYSTEM_PROPERTY_IDS.STATUS,
        {
          __typename: 'GraphqlSelectOptionPropertyValue',
          optionIds: [PROPERTY_OPTION_IDS.STATUS.NOT_STARTED],
        },
      ],
    ]);
  });
});

describe('createTask', () => {
  it('sends one create keyed by the client id and returns the server task', async () => {
    const server = { id: ID, properties: [] };
    answer({ data: { createTask: server } });
    const span = Telemetry.span.bind(Telemetry);
    const spy = vi.spyOn(Telemetry, 'span').mockImplementation(((
      name: string,
      operation: (span: Span) => Promise<unknown>
    ) =>
      span(name, (real: Span) =>
        operation(
          new Proxy(real, {
            get: (target, key) => {
              if (key === 'traceparent') return () => TRACEPARENT;
              const value = Reflect.get(target, key, target);
              return typeof value === 'function' ? value.bind(target) : value;
            },
          })
        )
      )) as typeof Telemetry.span);
    const result = await createTask(task());
    spy.mockRestore();
    expect(result._unsafeUnwrap()).toEqual({ kind: 'committed', task: server });
    const [, variables, context] = mock.execute.mock.calls[0];
    expect(variables.input).toMatchObject({
      id: ID,
      name: 'Ship it',
      markdown: 'Details',
    });
    expect(variables.input.properties).toHaveLength(2);
    expect(context.data.createTask.id).toBe(ID);
    expect(context.options.uuid).toBe(ID);
    expect(context[TRACE_PARENT_CONTEXT_KEY]).toBeDefined();
    // A queued replay after a reload joins the same trace through this.
    expect(context.options.clientMetadata).toEqual({
      admissionTraceparent: TRACEPARENT,
    });
    expect(context[TRACE_PARENT_CONTEXT_KEY].traceparent()).toBe(TRACEPARENT);
    expect(mock.refetch).toHaveBeenCalledWith(ID, 'document', {
      ownTouch: true,
      refreshGraphql: false,
    });
  });

  it('reads lists again only without the cache', async () => {
    mock.cacheHost.current = undefined;
    answer({ data: { createTask: { id: ID } } });
    await createTask(task());
    expect(mock.refetch).toHaveBeenCalledWith(ID, 'document', {
      ownTouch: true,
      refreshGraphql: true,
    });
  });

  it('resolves a queued create with its task once its queue sends it', async () => {
    answer({}, { kind: 'queued', transactionId: 'tx' });
    mock.waitForCommit.mockResolvedValue(undefined);
    const sent = { __typename: 'GraphqlSoupDocument', id: ID };
    mock.readRecords.mockResolvedValue({
      records: [{ recordKey: `GraphqlSoupDocument:${ID}`, record: sent }],
    });
    expect((await createTask(task()))._unsafeUnwrap()).toEqual({
      kind: 'committed-from-queue',
      task: sent,
    });
    expect(mock.waitForCommit).toHaveBeenCalledWith('tx');
    expect(mock.readRecords.mock.lastCall?.[2]).toEqual([
      `GraphqlSoupDocument:${ID}`,
    ]);
    expect(mock.refetch).toHaveBeenCalledOnce();
    expect(mock.dispose).toHaveBeenCalledOnce();
  });

  it('resolves a queued create without its task while a later edit waits to send', async () => {
    answer({}, { kind: 'queued', transactionId: 'tx' });
    mock.waitForCommit.mockResolvedValue(undefined);
    mock.readRecords.mockResolvedValue({
      records: [
        {
          recordKey: `GraphqlSoupDocument:${ID}`,
          record: { __typename: 'GraphqlSoupDocument', id: ID },
          identity: { mutationUuid: 'later', pending: true },
        },
      ],
    });
    expect((await createTask(task()))._unsafeUnwrap()).toEqual({
      kind: 'committed-from-queue',
      task: undefined,
    });
  });

  it('resolves a queued create without its task when the cache read fails', async () => {
    answer({}, { kind: 'queued', transactionId: 'tx' });
    mock.waitForCommit.mockResolvedValue(undefined);
    mock.readRecords.mockRejectedValue(new Error('closed'));
    vi.spyOn(console, 'warn').mockImplementation(() => {});
    expect((await createTask(task()))._unsafeUnwrap()).toEqual({
      kind: 'committed-from-queue',
      task: undefined,
    });
  });

  it('reports a queued create its queue could not send as failed', async () => {
    answer({}, { kind: 'queued', transactionId: 'tx' });
    mock.waitForCommit.mockRejectedValue(new Error('refused'));
    expect((await createTask(task()))._unsafeUnwrapErr()).toMatchObject({
      kind: 'failed',
    });
    expect(mock.refetch).not.toHaveBeenCalled();
    expect(mock.dispose).toHaveBeenCalledOnce();
  });

  it('carries the reason the server refused a queued create', async () => {
    answer({}, { kind: 'queued', transactionId: 'tx' });
    mock.waitForCommit.mockRejectedValue(
      new QueuedMutationFailed('in use', 'CONFLICT')
    );
    expect((await createTask(task()))._unsafeUnwrapErr()).toEqual({
      kind: 'refused',
      code: 'CONFLICT',
      message: 'in use',
    });
  });

  it('stops waiting for a queued create once its cache stops', async () => {
    answer({}, { kind: 'queued', transactionId: 'tx' });
    // The retired cache never reports the write.
    mock.waitForCommit.mockReturnValue(new Promise(() => {}));
    mock.cacheHost.current = { disabled: true };
    const failure = (await createTask(task()))._unsafeUnwrapErr();
    expect(failure).toMatchObject({ kind: 'failed' });
    expect(failure.kind === 'failed' && failure.error.message).toBe(
      'The cache stopped before the task was sent'
    );
    expect(mock.dispose).toHaveBeenCalledOnce();
  });

  it('carries the reason the server refused it', async () => {
    const error = new CombinedError({
      graphQLErrors: [{ message: 'in use', extensions: { code: 'CONFLICT' } }],
    });
    answer({}, { kind: 'permanently-failed', error });
    expect((await createTask(task()))._unsafeUnwrapErr()).toEqual({
      kind: 'refused',
      code: 'CONFLICT',
      message: 'in use',
    });
    expect(mock.refetch).not.toHaveBeenCalled();
  });

  it('reports a request that did not complete as failed', async () => {
    const error = new CombinedError({ networkError: new Error('offline') });
    answer({ error });
    expect((await createTask(task()))._unsafeUnwrapErr()).toMatchObject({
      kind: 'failed',
    });
  });
});

describe('inputCanIncludeTasks', () => {
  const NIL = '00000000-0000-0000-0000-000000000000';
  const list = (documentFilter?: unknown) => ({
    initial: { filters: documentFilter ? { documentFilter } : {} },
  });

  it.each([
    ['no document filter', list(), true],
    ['tasks', list({ literal: { subType: 'TASK' } }), true],
    ['a project', list({ literal: { projectId: 'p' } }), true],
    ['no documents', list({ literal: { id: NIL } }), false],
    ['skills', list({ literal: { subType: 'SKILL' } }), false],
    [
      'snippets and anything',
      list({
        and: {
          left: { literal: { subType: 'SNIPPET' } },
          right: { literal: { projectId: 'p' } },
        },
      }),
      false,
    ],
    ['not skills', list({ not: { literal: { subType: 'SKILL' } } }), true],
    ['a later page', { continuation: { cursor: 'c' } }, true],
  ])('%s: %s', (_, input, included) => {
    expect(inputCanIncludeTasks(input)).toBe(included);
  });

  it('reads again only the unmaintained lists that can show the task', async () => {
    const tasks = { document: 'tasks', variables: { input: list() } };
    const skills = {
      document: 'skills',
      variables: { input: list({ literal: { subType: 'SKILL' } }) },
    };
    mock.unmaintained = [tasks, skills];
    mock.disposition.mockReturnValue(undefined);
    mock.execute.mockReturnValue({
      toPromise: async () => ({ data: { createTask: {} } }),
    });
    await createTask(task());
    expect(mock.execute.mock.lastCall?.[2].options).toMatchObject({
      revalidations: [tasks],
    });
    mock.unmaintained = [];
  });
});

describe('taskListExcludes', () => {
  const NOT_STARTED = PROPERTY_OPTION_IDS.STATUS.NOT_STARTED;
  const property = (definitionId: string, value: object) => ({
    literal: { propertyDefinitionId: definitionId, value },
  });
  const and = (left: object, right: object) => ({ and: { left, right } });
  const list = (propertiesFilter?: object) => ({
    initial: { filters: propertiesFilter ? { propertiesFilter } : {} },
  });
  const project = (id: string) =>
    property(SYSTEM_PROPERTY_IDS.PROJECT, { entityRef: id });
  const status = (id: string) =>
    property(SYSTEM_PROPERTY_IDS.STATUS, { selectOption: id });

  it.each([
    ['no property filter', list(), false],
    ['its project', list(project('project')), false],
    ['its project in other letter case', list(project('PROJECT')), false],
    ['another project', list(project('other')), true],
    [
      'another project among other conditions',
      list(and(status(NOT_STARTED), project('other'))),
      true,
    ],
    ['its default status', list(status(NOT_STARTED)), false],
    [
      'another status',
      list(status(PROPERTY_OPTION_IDS.STATUS.COMPLETED)),
      true,
    ],
    [
      'a property it leaves unset',
      list(property(SYSTEM_PROPERTY_IDS.ASSIGNEES, { entityRef: 'me' })),
      false,
    ],
    [
      'either of two projects',
      list({ or: { left: project('other'), right: project('third') } }),
      false,
    ],
    ['not its project', list({ not: project('project') }), false],
  ])('%s: %s', (_, input, excluded) => {
    expect(taskListExcludes(input, task())).toBe(excluded);
  });

  it('matches an option id in either letter case', () => {
    const option = 'abcdef01-2345-4678-89ab-cdef01234567';
    const staged = task({
      properties: [
        ...task().properties,
        {
          definitionId: SYSTEM_PROPERTY_IDS.STATUS,
          value: { valueType: 'SELECT_STRING', values: [option] },
          input: { selectOption: option },
          definition: undefined,
        },
      ],
    });
    expect(taskListExcludes(list(status(option.toUpperCase())), staged)).toBe(
      false
    );
    expect(taskListExcludes(list(status(NOT_STARTED)), staged)).toBe(true);
  });

  it('keeps a list for another assignee, whom the project may add', () => {
    const assigned = task({
      properties: [
        ...task().properties,
        {
          definitionId: SYSTEM_PROPERTY_IDS.ASSIGNEES,
          value: {
            valueType: 'ENTITY',
            refs: [{ entity_type: 'USER', entity_id: 'me' }],
          },
          input: {
            multiEntityReference: [{ entityId: 'me', entityType: 'USER' }],
          },
          definition: undefined,
        },
      ],
    });
    const agentList = list(
      property(SYSTEM_PROPERTY_IDS.ASSIGNEES, { entityRef: 'project-agent' })
    );
    expect(taskListExcludes(agentList, assigned)).toBe(false);
  });

  it('adds no link to a mounted grouped list for another project', () => {
    const grouped = (filters: object) => ({
      document: GroupSoupDocument,
      variables: {
        input: {
          initial: {
            ...filters,
            groupBy: {
              field: 'PROPERTY',
              propertyDefinitionId: SYSTEM_PROPERTY_IDS.STATUS,
            },
          },
        },
      },
    });
    const record = optimisticTaskRecord(task(), 'owner', new Date(0));
    mock.active = [grouped(list(project('other')).initial)];
    expect(groupedTaskLinks(task(), record, new Date(0))).toEqual([]);
    mock.active = [grouped(list(project('project')).initial)];
    expect(groupedTaskLinks(task(), record, new Date(0))).toHaveLength(1);
    mock.active = [];
  });

  it('adds no link to a mounted grouped list whose documents have no tasks', () => {
    const record = optimisticTaskRecord(task(), 'owner', new Date(0));
    mock.active = [
      {
        document: GroupSoupDocument,
        variables: {
          input: {
            initial: {
              filters: {
                documentFilter: {
                  literal: { id: '00000000-0000-0000-0000-000000000000' },
                },
              },
              groupBy: {
                field: 'PROPERTY',
                propertyDefinitionId: SYSTEM_PROPERTY_IDS.STATUS,
              },
            },
          },
        },
      },
    ];
    expect(groupedTaskLinks(task(), record, new Date(0))).toEqual([]);
    mock.active = [];
  });
});
