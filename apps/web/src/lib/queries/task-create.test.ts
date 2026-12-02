import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '@property/constants';
import { CombinedError } from '@urql/core';
import { v4 as uuidv4, v7 as uuidv7 } from 'uuid';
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
}));

vi.mock('@graphql-cache/index', async (importOriginal) => ({
  ...(await importOriginal<typeof import('@graphql-cache/index')>()),
  executeOptimisticMutation: mock.execute,
  optimisticMutationDispositionOf: mock.disposition,
  readRecordsByKeys: mock.readRecords,
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: () => ({}),
  getGraphqlSoupCacheHost: () => mock.cacheHost.current,
  graphqlSoupSessionActive: () => true,
}));
vi.mock('./properties/graphql/mutation-settlements', () => ({
  observePropertyMutationSettlements: () => ({
    waitForCommit: mock.waitForCommit,
    dispose: mock.dispose,
  }),
}));
vi.mock('./auth/cached-user-id', () => ({ cachedUserId: () => 'owner' }));
vi.mock('./soup/cache', () => ({ refetchSoupEntity: mock.refetch }));
vi.mock('./soup/graphql/active-queries', () => ({
  getActiveGraphqlSoupRevalidations: () => [],
  getUnmaintainedGraphqlSoupRevalidations: () => mock.unmaintained,
}));

import {
  createTask,
  inputCanIncludeTasks,
  type NewTask,
  optimisticTaskRecord,
  taskCreateId,
} from './task-create';

const ID = uuidv7();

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
    const result = await createTask(task());
    expect(result._unsafeUnwrap()).toEqual({ kind: 'committed', task: server });
    const [, , variables, optimistic, options] = mock.execute.mock.calls[0];
    expect(variables.input).toMatchObject({
      id: ID,
      name: 'Ship it',
      markdown: 'Details',
    });
    expect(variables.input.properties).toHaveLength(2);
    expect(optimistic.createTask.id).toBe(ID);
    expect(options.uuid).toBe(ID);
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
    expect(mock.execute.mock.lastCall?.[4]).toMatchObject({
      revalidations: [tasks],
    });
    mock.unmaintained = [];
  });
});
