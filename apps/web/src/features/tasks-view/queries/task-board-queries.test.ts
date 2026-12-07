import { createSoupEntityRow } from '@app/features/soup/collection/rows';
import { PROPERTY_OPTION_IDS } from '@property/constants';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { PropertyOption } from '@property/types';
import { createRoot } from 'solid-js';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { createDateBucketBoundaries } from '../core/task-due-date';
import { boardEntity, boardProperty } from '../tests/task-board-fixture';
import { createTaskBoardQueries } from './task-board-queries';

const fixture = vi.hoisted(() => ({
  definitions: {} as Record<string, unknown>,
  projectQueries: [] as Record<string, unknown>[],
  projectIds: [] as string[],
  save: vi.fn(async (_input: unknown) => {}),
}));

vi.mock('@queries/storage/document-metadata', () => ({
  useDocumentAccessLevelsQuery: () => {
    throw new Error('Task permissions must not be prefetched');
  },
}));
vi.mock('@queries/properties/definitions', () => ({
  useListPropertiesQuery: () => fixture.definitions,
}));
vi.mock('@queries/properties/entity', () => ({
  useBulkSaveEntityPropertiesMutation: () => ({ mutateAsync: fixture.save }),
}));
vi.mock('@service-storage/graphql-soup', () => ({
  getGraphqlSoupClient: () => ({}),
}));
vi.mock('@app/features/projects/queries/project-identity', () => ({
  createProjectIdentityQuery: (
    _client: unknown,
    _user: unknown,
    id: () => string
  ) => {
    fixture.projectIds.push(id());
    return (
      fixture.projectQueries[fixture.projectIds.length - 1] ?? {
        isSuccess: false,
      }
    );
  },
}));

const disposers: (() => void)[] = [];

function setup(
  options: Partial<Parameters<typeof createTaskBoardQueries>[0]> = {}
) {
  return createRoot((dispose) => {
    disposers.push(dispose);
    return createTaskBoardQueries({
      rows: () => [createSoupEntityRow(boardEntity('one'))],
      grouping: () => 'status',
      searching: () => false,
      userId: () => 'viewer',
      ...options,
    });
  });
}

beforeEach(() => {
  fixture.projectQueries = [];
  fixture.projectIds = [];
  fixture.definitions = {
    isSuccess: false,
    get data() {
      throw new Error('pending data must not be read');
    },
  };
  fixture.save.mockReset();
  fixture.save.mockResolvedValue(undefined);
});

afterEach(() => {
  for (const dispose of disposers) {
    dispose();
  }
  disposers.length = 0;
});

it('allows task editing without a permission prefetch and keeps missing-row guards', () => {
  const source = setup();

  expect(source.actions.canEditTask('one')).toBe(true);
  expect(source.actions.canEditTask('missing')).toBe(false);
  expect(source.canEditProperty('missing', SYSTEM_PROPERTY_IDS.PRIORITY)).toBe(
    false
  );
  expect(fixture.projectIds).toEqual([]);
});

it('rejects status destinations that the status picker cannot assign', async () => {
  const future: PropertyOption = {
    id: 'f0000000-0000-4000-8000-000000000001',
    property_definition_id: SYSTEM_PROPERTY_IDS.STATUS,
    display_order: 5,
    value: { type: 'string', value: 'Future status' },
    status: { category: 'started' },
    color: null,
    created_at: '2026-01-01T00:00:00Z',
    updated_at: '2026-01-01T00:00:00Z',
  };
  fixture.definitions = {
    isSuccess: true,
    data: [
      {
        definition: boardProperty(
          SYSTEM_PROPERTY_IDS.STATUS,
          null,
          'SELECT_STRING'
        ).definition,
        property_options: [future],
      },
    ],
  };
  const source = setup();

  expect(source.actions.canMoveTo('status', future.id)).toBe(false);
  await expect(
    source.actions.save(
      {
        id: 'one',
        fromLane: PROPERTY_OPTION_IDS.STATUS.NOT_STARTED,
        toLane: future.id,
      },
      'status'
    )
  ).rejects.toThrow('no longer editable');
  expect(fixture.save).not.toHaveBeenCalled();
});

it('blocks overlapping property writes and restores editability when a write fails', async () => {
  fixture.definitions = {
    isSuccess: true,
    data: [
      boardProperty(SYSTEM_PROPERTY_IDS.PRIORITY, null, 'SELECT_STRING')
        .definition,
    ],
  };
  let reject!: (error: Error) => void;
  fixture.save.mockImplementationOnce(
    () =>
      new Promise<void>((_resolve, fail) => {
        reject = fail;
      })
  );
  const source = setup();
  const property = source.property('one', SYSTEM_PROPERTY_IDS.PRIORITY)!;
  const values = {
    valueType: 'SELECT_STRING' as const,
    values: [PROPERTY_OPTION_IDS.PRIORITY.HIGH],
  };
  const pending = source.saveProperty('one', property, values);
  const failed = expect(pending).rejects.toThrow('rejected');

  expect(source.actions.canEditTask('one')).toBe(false);
  await expect(source.saveProperty('one', property, values)).rejects.toThrow(
    'no longer editable'
  );
  await expect(
    source.actions.save(
      { id: 'one', fromLane: '', toLane: PROPERTY_OPTION_IDS.PRIORITY.HIGH },
      'priority'
    )
  ).rejects.toThrow('no longer editable');
  reject(new Error('rejected'));
  await failed;

  expect(fixture.save).toHaveBeenCalledOnce();
  expect(source.actions.canEditTask('one')).toBe(true);
});

it('attempts project moves without destination edit access and preserves column labels', async () => {
  fixture.definitions = {
    isSuccess: true,
    data: [boardProperty(SYSTEM_PROPERTY_IDS.PROJECT, null).definition],
  };
  fixture.projectQueries = [
    {
      isSuccess: true,
      data: { id: 'launch', name: 'Launch', access: 'view' },
    },
  ];
  const source = setup({
    grouping: () => 'project',
    rows: () => [
      createSoupEntityRow(boardEntity('one'), { groupId: 'launch' }),
    ],
  });

  expect(source.columns().find((column) => column.id === 'launch')?.label).toBe(
    'Launch'
  );
  expect(fixture.projectIds).toEqual(['launch']);
  expect(source.actions.canMoveTo('project', 'launch')).toBe(true);

  fixture.save.mockRejectedValueOnce(new Error('server rejected'));
  await expect(
    source.actions.save(
      { id: 'one', fromLane: '', toLane: 'launch' },
      'project'
    )
  ).rejects.toThrow('server rejected');
  expect(fixture.save).toHaveBeenCalledOnce();
});

it('releases the property lock after a server rejects a project write', async () => {
  fixture.definitions = {
    isSuccess: true,
    data: [boardProperty(SYSTEM_PROPERTY_IDS.PROJECT, null).definition],
  };
  const source = setup();
  const property = source.property('one', SYSTEM_PROPERTY_IDS.PROJECT)!;
  const values = {
    valueType: 'ENTITY' as const,
    refs: [{ entity_id: 'launch', entity_type: 'INITIATIVE' as const }],
  };
  fixture.save.mockRejectedValueOnce(new Error('server rejected'));

  await expect(source.saveProperty('one', property, values)).rejects.toThrow(
    'server rejected'
  );
  expect(source.actions.canEditTask('one')).toBe(true);
  expect(fixture.save).toHaveBeenCalledOnce();

  await source.saveProperty('one', property, values);
  expect(fixture.save).toHaveBeenCalledTimes(2);
});

it('saves deadline moves through the shared DATE mutation and rejects mismatched buckets', async () => {
  fixture.definitions = {
    isSuccess: true,
    data: [
      boardProperty(SYSTEM_PROPERTY_IDS.DUE_DATE, null, 'DATE').definition,
    ],
  };
  const calendar = createDateBucketBoundaries(
    new Date('2026-10-21T18:00:00Z'),
    'America/New_York'
  );
  const source = setup({
    grouping: () => 'due_date',
    calendar: () => calendar,
  });
  await expect(
    source.actions.save(
      {
        id: 'one',
        fromLane: 'no_due_date',
        toLane: 'tomorrow',
        dueDate: calendar.boundaries.today,
      },
      'due_date'
    )
  ).rejects.toThrow('outside the destination bucket');
  expect(fixture.save).not.toHaveBeenCalled();
  await source.actions.save(
    {
      id: 'one',
      fromLane: 'no_due_date',
      toLane: 'tomorrow',
      dueDate: calendar.boundaries.tomorrow,
    },
    'due_date'
  );
  expect(fixture.save).toHaveBeenLastCalledWith({
    properties: [
      expect.objectContaining({
        entityId: 'one',
        entityType: 'TASK',
        apiValues: {
          valueType: 'DATE',
          value: new Date('2026-10-22T04:00:00.000Z'),
        },
      }),
    ],
  });
  await source.actions.save(
    { id: 'one', fromLane: 'today', toLane: 'no_due_date', dueDate: null },
    'due_date'
  );
  expect(fixture.save).toHaveBeenLastCalledWith({
    properties: [
      expect.objectContaining({
        apiValues: { valueType: 'DATE', value: null },
      }),
    ],
  });
});
it('keeps a due time on the new day and saves a start left after it first, to the same moment', async () => {
  fixture.definitions = {
    isSuccess: true,
    data: [
      boardProperty(SYSTEM_PROPERTY_IDS.DUE_DATE, null, 'DATE').definition,
      boardProperty(SYSTEM_PROPERTY_IDS.START_DATE, null, 'DATE').definition,
    ],
  };
  const calendar = createDateBucketBoundaries(
    new Date('2026-10-21T18:00:00Z'),
    'America/New_York'
  );
  const task = boardEntity('one', [
    boardProperty(
      SYSTEM_PROPERTY_IDS.START_DATE,
      { type: 'Date', value: '2026-10-22T19:00:00Z', has_time: true },
      'DATE'
    ),
    boardProperty(
      SYSTEM_PROPERTY_IDS.DUE_DATE,
      { type: 'Date', value: '2026-10-28T21:00:00Z', has_time: true },
      'DATE'
    ),
  ]);
  const source = setup({
    rows: () => [createSoupEntityRow(task)],
    grouping: () => 'due_date',
    calendar: () => calendar,
  });
  await source.actions.save(
    {
      id: 'one',
      fromLane: 'next_7_days',
      toLane: 'today',
      dueDate: calendar.boundaries.today,
    },
    'due_date'
  );
  // 5 PM on Oct 28 moved to Oct 21 is 5 PM there; the 3 PM start on Oct 22 follows it.
  const moved = {
    valueType: 'DATE',
    value: new Date('2026-10-21T21:00:00Z'),
    hasTime: true,
  };
  expect(fixture.save).toHaveBeenLastCalledWith({
    properties: [
      expect.objectContaining({
        property: expect.objectContaining({
          id: SYSTEM_PROPERTY_IDS.START_DATE,
        }),
        apiValues: moved,
      }),
      expect.objectContaining({
        property: expect.objectContaining({ id: SYSTEM_PROPERTY_IDS.DUE_DATE }),
        apiValues: moved,
      }),
    ],
  });
});

it('orders project columns by name with No Project last, even from search results', () => {
  fixture.projectQueries = [
    { isSuccess: true, data: { id: 'zeta', name: 'Zeta', access: 'view' } },
    { isSuccess: true, data: { id: 'alpha', name: 'Alpha', access: 'view' } },
  ];
  const reference = (id: string) =>
    boardProperty(SYSTEM_PROPERTY_IDS.PROJECT, {
      type: 'EntityReference',
      value: [{ entity_id: id, entity_type: 'INITIATIVE' }],
    });
  const source = setup({
    grouping: () => 'project',
    searching: () => true,
    rows: () => [
      createSoupEntityRow(boardEntity('one', [reference('zeta')])),
      createSoupEntityRow(boardEntity('two')),
      createSoupEntityRow(boardEntity('three', [reference('alpha')])),
    ],
  });

  expect(source.columns().map((column) => column.label)).toEqual([
    'Alpha',
    'Zeta',
    'No Project',
  ]);
});
