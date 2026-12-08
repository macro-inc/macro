import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { describe, expect, it, vi } from 'vitest';
import {
  TASK_DEFAULT_GROUP_BY,
  withoutStartDateGrouping,
  withoutStartDateSort,
} from '../constants';
import {
  createDateBucketBoundaries,
  taskDueDatePredicate,
  taskStartDatePredicate,
} from '../core/task-due-date';
import {
  setTaskAssigneeSelected,
  taskAssigneeOptions,
  taskAssigneeSelection,
} from '../filters/task-assignee-selection';
import {
  captureTaskSavedView,
  decodeTaskSavedView,
  materializeTaskSavedView,
  readTaskSavedView,
} from '../filters/task-saved-view';
import { type BuildTaskQueryOptions, buildTaskSoupInput } from './task-query';
import { buildTaskSearchRequest } from './task-search';

vi.mock('@service-storage/websocket', () => ({
  storageWS: { reconnectIfDisconnected: vi.fn() },
  createWebSocketJob: vi.fn(),
}));
vi.mock('@service-connection/websocket', () => ({
  ws: { addEventListener: vi.fn(), send: vi.fn() },
  state: () => 'closed',
  createConnectionBlockWebsocketEffect: vi.fn(),
  createConnectionWebsocketEffect: vi.fn(),
}));

type Tree = Record<string, unknown>;
const lit = (literal: Record<string, unknown>): Tree => ({ literal });
const and = (...trees: Tree[]) =>
  trees.reduce((left, right) => ({ and: { left, right } }));
const or = (...trees: Tree[]) =>
  trees.reduce((left, right) => ({ or: { left, right } }));
const not = (tree: Tree): Tree => ({ not: tree });
const TASK = lit({ subType: 'TASK' });
const entityRef = (propertyDefinitionId: string, entityRef: string) =>
  lit({ propertyDefinitionId, value: { entityRef } });
const taskDates = (
  propertyDefinitionId: string,
  dateRange: { start?: string; end?: string }
) => lit({ propertyDefinitionId, entityType: 'TASK', value: { dateRange } });

/** A task list's Soup input, by the parts these tests read. */
function taskQuery(options: BuildTaskQueryOptions) {
  const input = buildTaskSoupInput(options);
  return {
    input,
    filters: input.filters,
    documents: input.filters?.documentFilter,
    properties: input.filters?.propertiesFilter,
    crm: input.filters?.crmAssociation,
    sort: {
      sortMethod: input.sortMethod,
      sortPropertyDefinitionId: input.sortPropertyDefinitionId,
      sortDirection: input.sortDirection,
    },
    groupBy: 'groupBy' in input ? input.groupBy : undefined,
  };
}

const options: BuildTaskQueryOptions = {
  tab: 'team-tasks',
  userId: 'user',
  facets: { status: ['in-progress'] },
  groupBy: 'status',
  sort: [{ id: 'updated_at', reversed: true }],
};

describe('task reference scope', () => {
  const reference = {
    propertyDefinitionId: '00000001-0000-0000-0000-00000000000c',
    entityId: 'company-1',
  };

  it('ANDs the referencing property into the list query', () => {
    const query = taskQuery({ ...options, facets: {}, reference });
    expect(query.documents).toEqual(TASK);
    expect(query.properties).toEqual(
      entityRef(reference.propertyDefinitionId, 'company-1')
    );
  });

  it('keeps the scope when searching', () => {
    const request = buildTaskSearchRequest({
      query: 'renewal',
      matchType: 'partial',
      tab: 'team-tasks',
      userId: 'user',
      facets: {},
      reference,
    });
    expect(request.body.filters?.property_filters).toEqual([
      {
        property_definition_id: reference.propertyDefinitionId,
        entity_type: 'TASK',
        entity_ids: ['company-1'],
      },
    ]);
  });
});

describe('task CRM scope', () => {
  it('preserves activity membership in list, search, board and Gantt queries', () => {
    const list = taskQuery({
      ...options,
      crm: { type: 'activity' },
      groupBy: 'date',
    });
    const search = taskQuery({
      ...options,
      crm: { type: 'activity' },
      groupBy: 'date',
      nameContains: 'renewal',
    });
    const board = taskQuery({
      ...options,
      crm: { type: 'activity' },
      groupBy: 'project',
      board: true,
    });
    const gantt = taskQuery({
      ...options,
      crm: { type: 'activity' },
      groupBy: 'status',
    });
    for (const query of [list, search, board, gantt]) {
      expect(query.crm).toEqual({ activity: true });
      expect(JSON.stringify(query.filters)).not.toContain('company-1');
    }
    expect(list.groupBy).toEqual({ field: 'DATE' });
    expect(search.documents).toEqual(
      and(TASK, lit({ nameContains: 'renewal' }))
    );
    expect(board.groupBy).toEqual({
      field: 'PROPERTY',
      propertyDefinitionId: '00000001-0000-0000-0000-000000000014',
    });
    expect(gantt.groupBy).toEqual({
      field: 'PROPERTY',
      propertyDefinitionId: '00000001-0000-0000-0000-000000000002',
    });
  });

  it('scopes the list to the record without a property-only filter', () => {
    const query = taskQuery({
      ...options,
      facets: {},
      crm: { type: 'company', id: 'company-1' },
    });
    expect(query.crm).toEqual({ company: 'company-1' });
    expect(query.properties).toBeUndefined();
    expect(query.documents).toEqual(TASK);
    // Grouping and sort still apply to the scoped list.
    expect(query.groupBy).toEqual({
      field: 'PROPERTY',
      propertyDefinitionId: '00000001-0000-0000-0000-000000000002',
    });
  });

  it('searches by name inside the same scope', () => {
    const query = taskQuery({
      ...options,
      facets: {},
      crm: { type: 'contact', id: 'contact-1' },
      nameContains: 'renewal',
    });
    expect(query.crm).toEqual({ contact: 'contact-1' });
    expect(query.documents).toEqual(
      and(TASK, lit({ nameContains: 'renewal' }))
    );
  });
});

it('uses explicit Project property grouping for board editing and Project grouping for lists', () => {
  const boardQuery = taskQuery({
    ...options,
    groupBy: 'project',
    board: true,
  });
  const listQuery = taskQuery({ ...options, groupBy: 'project' });
  const sortedBoardQuery = taskQuery({ ...options, board: true });

  expect(boardQuery.groupBy).toEqual({
    field: 'PROPERTY',
    propertyDefinitionId: '00000001-0000-0000-0000-000000000014',
  });
  expect(listQuery.groupBy).toEqual({
    field: 'PROJECT',
  });
  expect(sortedBoardQuery.sort).toMatchObject({
    sortMethod: 'UPDATED_AT',
    sortDirection: 'ASC',
  });
});

const calendar = createDateBucketBoundaries(
  new Date('2026-11-01T18:00:00Z'),
  'America/New_York'
);

it('combines an exclusive overdue bound with status independently and freezes deadline grouping', () => {
  const dueDate = taskDueDatePredicate({ type: 'overdue' }, calendar);
  const query = taskQuery({
    ...options,
    groupBy: 'due_date',
    sort: [{ id: 'due_date_earliest' }],
    dueDate,
    calendar,
  });
  expect(query.sort.sortMethod).toBe('PROPERTY');
  expect(query.sort.sortDirection).toBe('ASC');
  expect(query.sort.sortPropertyDefinitionId).toBe(
    '00000001-0000-0000-0000-000000000004'
  );
  expect(query.groupBy).toMatchObject({
    field: 'PROPERTY',
    propertyDefinitionId: '00000001-0000-0000-0000-000000000004',
    bucketing: {
      type: 'DATE_RANGES',
      missingValueBucketKey: 'no_due_date',
      ranges: [
        { key: 'overdue', start: null, end: calendar.boundaries.today },
        {
          key: 'today',
          start: calendar.boundaries.today,
          end: calendar.boundaries.tomorrow,
        },
        {
          key: 'tomorrow',
          start: calendar.boundaries.tomorrow,
          end: calendar.boundaries.day_two,
        },
        {
          key: 'next_7_days',
          start: calendar.boundaries.day_two,
          end: calendar.boundaries.day_eight,
        },
        { key: 'later', start: calendar.boundaries.day_eight, end: null },
      ],
    },
  });
  expect(JSON.stringify(query.properties)).toContain(
    '2026-11-01T04:00:00.000Z'
  );
  expect(JSON.stringify(query.properties)).toContain(
    '00000001-0000-0000-0002-000000000002'
  );
  expect(JSON.stringify(query.properties)).toContain('"end"');
  expect(JSON.stringify(query.properties)).toContain('"entityType":"TASK"');
  expect(JSON.stringify(query.properties)).not.toContain('"start"');
});

it('negates date presence and keeps due sorting out of scoped text search', () => {
  const query = taskQuery({
    ...options,
    facets: {},
    dueDate: { hasDate: false },
    sort: [{ id: 'due_date_latest' }],
    searching: true,
    nameContains: 'renewal',
  });
  expect(query.properties).toEqual(
    not(taskDates('00000001-0000-0000-0000-000000000004', {}))
  );
  expect(query.sort.sortMethod).toBe('UPDATED_AT');
});

it.each(['due_date_earliest', 'due_date_latest'] as const)(
  'uses the supported %s wire contract for flat and grouped task requests',
  (sort) => {
    for (const groupBy of ['none', 'due_date'] as const) {
      const query = taskQuery({
        ...options,
        groupBy,
        calendar,
        sort: [{ id: sort }],
      });
      expect(query.input.limit).toBe(100);
      expect(query.sort).toEqual({
        sortMethod: 'PROPERTY',
        sortPropertyDefinitionId: '00000001-0000-0000-0000-000000000004',
        sortDirection: sort === 'due_date_earliest' ? 'ASC' : 'DESC',
      });
      // Exclude the project entity itself, not children of a nil parent.
      expect(query.filters?.projectFilter).toEqual(
        lit({ projectIdSelf: '00000000-0000-0000-0000-000000000000' })
      );
    }
  }
);

it.each([
  ['status', SYSTEM_PROPERTY_IDS.STATUS, 'ASC', 'DESC'],
  ['priority', SYSTEM_PROPERTY_IDS.PRIORITY, 'DESC', 'ASC'],
] as const)(
  'uses stored option order and reversible default direction for %s',
  (id, property, direction, reversed) => {
    expect(taskQuery({ ...options, sort: [{ id }] }).sort).toMatchObject({
      sortMethod: 'PROPERTY',
      sortPropertyDefinitionId: property,
      sortDirection: direction,
    });
    expect(
      taskQuery({ ...options, sort: [{ id, reversed: true }] }).sort
        .sortDirection
    ).toBe(reversed);
  }
);
it('sends the whole-day zone with grouped and flat inputs only when given one', () => {
  for (const groupBy of ['status', 'none'] as const) {
    const zoned = buildTaskSoupInput({
      ...options,
      groupBy,
      timeZone: 'Europe/Berlin',
    });
    expect('groupBy' in zoned).toBe(groupBy !== 'none');
    expect(zoned.timeZone).toBe('Europe/Berlin');
    expect(buildTaskSoupInput({ ...options, groupBy })).not.toHaveProperty(
      'timeZone'
    );
  }
});

describe('start dates', () => {
  it('groups by Start Date with its own past and missing buckets, filters and sorts on it', () => {
    const startDate = taskStartDatePredicate({ type: 'started' }, calendar);
    const query = taskQuery({
      ...options,
      facets: {},
      groupBy: 'start_date',
      sort: [{ id: 'start_date_earliest', reversed: true }],
      startDate,
      calendar,
    });
    expect(query.sort).toMatchObject({
      sortMethod: 'PROPERTY',
      sortPropertyDefinitionId: SYSTEM_PROPERTY_IDS.START_DATE,
      sortDirection: 'ASC',
    });
    expect(query.groupBy).toMatchObject({
      field: 'PROPERTY',
      propertyDefinitionId: SYSTEM_PROPERTY_IDS.START_DATE,
      bucketing: {
        type: 'DATE_RANGES',
        missingValueBucketKey: 'no_start_date',
        ranges: [
          { key: 'started', start: null, end: calendar.boundaries.today },
          { key: 'today' },
          { key: 'tomorrow' },
          { key: 'next_7_days' },
          { key: 'later' },
        ],
      },
    });
    expect(query.properties).toEqual(
      taskDates(SYSTEM_PROPERTY_IDS.START_DATE, {
        end: calendar.boundaries.today,
      })
    );
  });

  it('filters on both dates at once and keeps start sorting out of text search', () => {
    const query = taskQuery({
      ...options,
      facets: {},
      dueDate: taskDueDatePredicate({ type: 'has_due_date' }, calendar),
      startDate: taskStartDatePredicate({ type: 'no_start_date' }, calendar),
      sort: [{ id: 'start_date_latest' }],
      searching: true,
    });
    expect(query.properties).toEqual(
      and(
        taskDates(SYSTEM_PROPERTY_IDS.DUE_DATE, {}),
        not(taskDates(SYSTEM_PROPERTY_IDS.START_DATE, {}))
      )
    );
    expect(query.sort.sortMethod).toBe('UPDATED_AT');
    expect(
      buildTaskSearchRequest({
        query: 'launch',
        matchType: 'partial',
        tab: 'team-tasks',
        userId: 'user',
        facets: {},
        startDate: taskStartDatePredicate(
          { type: 'range', start: '2026-11-02', end: '2026-11-03' },
          calendar
        ),
      }).body.filters?.property_filters
    ).toContainEqual({
      property_definition_id: SYSTEM_PROPERTY_IDS.START_DATE,
      entity_type: 'TASK',
      date_range: {
        start: '2026-11-02T05:00:00.000Z',
        end: '2026-11-04T05:00:00.000Z',
      },
    });
  });

  it('falls back to the tab grouping and Updated sort when start dates are off', () => {
    expect(withoutStartDateGrouping('start_date', 'my-tasks')).toBe(
      TASK_DEFAULT_GROUP_BY['my-tasks']
    );
    expect(withoutStartDateGrouping('start_date', 'created-by-me')).toBe(
      TASK_DEFAULT_GROUP_BY['created-by-me']
    );
    expect(withoutStartDateGrouping('due_date', 'my-tasks')).toBe('due_date');
    expect(withoutStartDateSort([{ id: 'start_date_latest' }])).toEqual([
      { id: 'updated_at' },
    ]);
    const due = [{ id: 'due_date_earliest' as const }];
    expect(withoutStartDateSort(due)).toBe(due);
    const query = taskQuery({
      ...options,
      groupBy: withoutStartDateGrouping('start_date', 'team-tasks'),
      sort: withoutStartDateSort([{ id: 'start_date_earliest' }]),
      calendar,
    });
    expect(query.sort).toMatchObject({ sortMethod: 'UPDATED_AT' });
    expect(query.groupBy).toEqual({
      field: 'PROPERTY',
      propertyDefinitionId: SYSTEM_PROPERTY_IDS.PRIORITY,
    });
  });

  it('round-trips a start-date filter, grouping and sort through a saved view', () => {
    const captured = captureTaskSavedView({
      tab: 'team-tasks',
      facets: {},
      groupBy: 'start_date',
      sort: [{ id: 'start_date_latest' }],
      startDate: { type: 'next_7_days' },
      dueDate: { type: 'has_due_date' },
      context: { tagPropertyDefinitionByOptionId: new Map() },
    });
    expect(captured.isOk()).toBe(true);
    if (captured.isErr()) return;
    const { config, issues } = readTaskSavedView(captured.value);
    expect(issues).toEqual([]);
    expect(materializeTaskSavedView(config)).toMatchObject({
      groupBy: 'start_date',
      sort: [{ id: 'start_date_latest', reversed: false }],
      startDate: { type: 'next_7_days' },
      dueDate: { type: 'has_due_date' },
    });
  });
});

it('sorts titles A to Z by default and Z to A when reversed', () => {
  expect(taskQuery({ ...options, sort: [{ id: 'title' }] }).sort).toEqual({
    sortMethod: 'NAME',
    sortPropertyDefinitionId: undefined,
    sortDirection: 'ASC',
  });
  expect(
    taskQuery({ ...options, sort: [{ id: 'title', reversed: true }] }).sort
      .sortDirection
  ).toBe('DESC');
});

describe('saved task presentation', () => {
  it('reads and captures a tree layout as tree', () => {
    const captured = captureTaskSavedView({
      tab: 'team-tasks',
      facets: {},
      layout: 'tree',
      context: { tagPropertyDefinitionByOptionId: new Map() },
    })._unsafeUnwrap();
    const { config, issues } = readTaskSavedView(captured);
    expect(issues).toEqual([]);
    expect(config.layout).toBe('tree');
    expect(materializeTaskSavedView(config).layout).toBe('tree');
  });

  it('round-trips layout, grouping, and ordered sorts through capture, read, and materialization', () => {
    const captured = captureTaskSavedView({
      tab: 'team-tasks',
      facets: {},
      layout: 'gantt',
      groupBy: 'project',
      sort: [
        { id: 'created_at', reversed: true },
        { id: 'viewed_at', reversed: false },
      ],
      context: { tagPropertyDefinitionByOptionId: new Map() },
    });
    expect(captured.isOk()).toBe(true);
    if (captured.isErr()) return;

    const { config, issues } = readTaskSavedView(captured.value);
    expect(issues).toEqual([]);
    expect(config.layout).toBe('gantt');
    expect(config.groupBy).toBe('project');
    expect(config.sort).toEqual([
      { id: 'created_at', reversed: true },
      { id: 'viewed_at', reversed: false },
    ]);
    const restored = materializeTaskSavedView(config);
    expect(restored.layout).toBe('gantt');
    expect(restored.groupBy).toBe('project');
    expect(
      taskQuery({
        ...options,
        ...restored,
        dueDate: taskDueDatePredicate(restored.dueDate, calendar),
        startDate: undefined,
      }).groupBy
    ).toEqual({
      field: 'PROJECT',
    });
    expect(restored.sort).toEqual(config.sort);
    expect(
      taskQuery({
        ...options,
        ...restored,
        dueDate: taskDueDatePredicate(restored.dueDate, calendar),
        startDate: undefined,
        groupBy: 'none',
      }).sort
    ).toMatchObject({ sortMethod: 'CREATED_AT', sortDirection: 'ASC' });
  });

  it.each([
    { type: 'overdue' as const },
    { type: 'no_due_date' as const },
    { type: 'range' as const, start: '2026-10-21', end: '2026-10-28' },
  ])(
    'restores saved due-date filter %j with due grouping and property sorts',
    (dueDate) => {
      const captured = captureTaskSavedView({
        tab: 'team-tasks',
        facets: { status: ['in-progress'] },
        dueDate,
        groupBy: 'due_date',
        sort: [{ id: 'due_date_earliest' }, { id: 'priority', reversed: true }],
        context: { tagPropertyDefinitionByOptionId: new Map() },
      });
      expect(captured.isOk()).toBe(true);
      if (captured.isErr()) return;
      const { config, issues } = readTaskSavedView(captured.value);
      expect(issues).toEqual([]);
      const restored = materializeTaskSavedView(config);
      expect(restored.dueDate).toEqual(dueDate);
      expect(restored.groupBy).toBe('due_date');
      expect(restored.sort).toEqual([
        { id: 'due_date_earliest', reversed: false },
        { id: 'priority', reversed: true },
      ]);
      const query = taskQuery({
        ...options,
        ...restored,
        dueDate: taskDueDatePredicate(restored.dueDate, calendar),
        startDate: undefined,
        calendar,
      });
      expect(query.sort).toMatchObject({
        sortMethod: 'PROPERTY',
        sortPropertyDefinitionId: SYSTEM_PROPERTY_IDS.DUE_DATE,
        sortDirection: 'ASC',
      });
      expect(query.properties).toBeDefined();
      expect(query.groupBy).toMatchObject({ field: 'PROPERTY' });
    }
  );

  it('skips invalid dates without dropping supported filters and presentation', () => {
    const captured = captureTaskSavedView({
      tab: 'team-tasks',
      facets: {},
      dueDate: { type: 'range', start: '2026-11-02', end: '2026-11-01' },
      context: { tagPropertyDefinitionByOptionId: new Map() },
    });
    expect(captured.isErr()).toBe(true);
    const { config, issues } = readTaskSavedView({
      kind: 'tasks',
      version: 1,
      filters: {
        statusOptionIds: [],
        priorityOptionIds: [],
        assignees: [],
        creators: [],
        tags: [],
      },
      dueDate: { type: 'range', start: 'invalid', end: '2026-10-28' },
      groupBy: 'due_date',
      sort: [{ id: 'status', reversed: true }],
    });
    expect(issues.map(({ path }) => path.join('.'))).toContain('dueDate');
    expect(materializeTaskSavedView(config)).toMatchObject({
      dueDate: undefined,
      groupBy: 'due_date',
      sort: [{ id: 'status', reversed: true }],
    });
  });

  it('uses the first saved sort and its direction rather than later sorts', () => {
    const { config } = readTaskSavedView({
      kind: 'tasks',
      version: 1,
      filters: {
        statusOptionIds: [],
        priorityOptionIds: [],
        assignees: [],
        creators: [],
        tags: [],
      },
      layout: 'board',
      sort: [
        { id: 'viewed_at', reversed: false },
        { id: 'created_at', reversed: true },
      ],
    });
    const restored = materializeTaskSavedView(config);
    expect(restored.layout).toBe('board');
    expect(
      taskQuery({
        ...options,
        ...restored,
        dueDate: taskDueDatePredicate(restored.dueDate, calendar),
        startDate: undefined,
        groupBy: 'none',
      }).sort
    ).toMatchObject({ sortMethod: 'VIEWED_AT', sortDirection: 'DESC' });
  });

  it('keeps supported filters and sorts when future presentation settings are malformed', () => {
    const status = '30000000-0000-4000-8000-000000000001';
    const { config, issues } = readTaskSavedView({
      kind: 'tasks',
      version: 1,
      filters: {
        statusOptionIds: [status],
        priorityOptionIds: [],
        assignees: [],
        creators: [],
        tags: [],
      },
      layout: 'timeline',
      groupBy: 'future_group',
      sort: [
        { id: 'future_sort', reversed: true },
        { id: 'created_at', reversed: true },
        { id: 'viewed_at', reversed: 'yes' },
      ],
    });
    expect(issues.map(({ path }) => path.join('.'))).toEqual(
      expect.arrayContaining([
        'layout',
        'groupBy',
        'sort.0.id',
        'sort.2.reversed',
      ])
    );
    const restored = materializeTaskSavedView(config);
    expect(restored.layout).toBe('list');
    expect(restored.groupBy).toBe('priority');
    expect(restored.sort).toEqual([{ id: 'created_at', reversed: true }]);
    expect(restored.facets.status).toEqual([status]);
    const query = taskQuery({
      ...options,
      ...restored,
      dueDate: taskDueDatePredicate(restored.dueDate, calendar),
      startDate: undefined,
      groupBy: 'none',
    });
    expect(JSON.stringify(query.properties)).toContain(status);
    expect(query.sort).toMatchObject({
      sortMethod: 'CREATED_AT',
      sortDirection: 'ASC',
    });
  });

  it('defaults missing optional layout, grouping, and sort settings', () => {
    const saved = {
      kind: 'tasks',
      version: 1,
      filters: {
        statusOptionIds: [],
        priorityOptionIds: [],
        assignees: [],
        creators: [],
        tags: [],
      },
    };
    const decoded = decodeTaskSavedView(saved);
    expect(decoded.isOk()).toBe(true);
    const { config, issues } = readTaskSavedView(saved);
    expect(issues).toEqual([]);
    expect(config.layout).toBe('list');
    expect(config.groupBy).toBe('priority');
    expect(config.sort).toEqual([{ id: 'updated_at', reversed: false }]);
    expect(materializeTaskSavedView(config)).toMatchObject({
      layout: 'list',
      groupBy: 'priority',
      sort: [{ id: 'updated_at', reversed: false }],
    });
  });
});

describe('saved task filter execution', () => {
  it('captures built-in person restrictions as OR filters for each viewer', () => {
    for (const { tab, facets } of [
      {
        tab: 'my-tasks' as const,
        facets: { assignees: ['macro|fixed@example.com'] },
      },
      {
        tab: 'created-by-me' as const,
        facets: { 'created-by': ['macro|fixed@example.com'] },
      },
    ]) {
      const captured = captureTaskSavedView({
        tab,
        facets,
        context: { tagPropertyDefinitionByOptionId: new Map() },
      });
      expect(captured.isOk()).toBe(true);
      if (captured.isErr()) continue;
      const restored = materializeTaskSavedView(captured.value);
      for (const viewer of ['macro|a@example.com', 'macro|b@example.com']) {
        const query = taskQuery({
          ...options,
          ...restored,
          dueDate: taskDueDatePredicate(restored.dueDate, calendar),
          startDate: undefined,
          userId: viewer,
        });
        const search = buildTaskSearchRequest({
          ...restored,
          dueDate: taskDueDatePredicate(restored.dueDate, calendar),
          startDate: undefined,
          query: 'review',
          matchType: 'partial',
          userId: viewer,
        });
        if (tab === 'my-tasks') {
          expect(query.documents).toEqual(TASK);
          expect(query.properties).toEqual(
            or(
              entityRef('00000001-0000-0000-0000-000000000001', viewer),
              entityRef(
                '00000001-0000-0000-0000-000000000001',
                'macro|fixed@example.com'
              )
            )
          );
          expect(
            search.body.filters?.property_filters?.[0]?.entity_ids
          ).toEqual(['macro|fixed@example.com', viewer]);
        } else {
          expect(query.documents).toEqual(
            and(
              TASK,
              or(
                lit({ owner: viewer }),
                lit({ owner: 'macro|fixed@example.com' })
              )
            )
          );
          expect(search.body.filters?.document_filters?.owners).toEqual([
            'macro|fixed@example.com',
            viewer,
          ]);
        }
      }
    }
  });
  it('applies supported saved filters while omitting malformed entries and conflicting bindings', () => {
    const { config, issues } = readTaskSavedView({
      kind: 'tasks',
      version: 1,
      filters: {
        statusOptionIds: ['invalid'],
        priorityOptionIds: [],
        assignees: [{ type: 'viewer' }, { type: 'robot' }],
        creators: [],
        tags: [
          {
            optionId: '20000000-0000-4000-8000-000000000001',
            propertyDefinitionId: '10000000-0000-4000-8000-000000000001',
          },
          {
            optionId: '20000000-0000-4000-8000-000000000001',
            propertyDefinitionId: '10000000-0000-4000-8000-000000000002',
          },
        ],
        futureFilter: ['unsupported'],
      },
    });
    const restored = materializeTaskSavedView(config);
    const query = taskQuery({
      ...options,
      ...restored,
      dueDate: taskDueDatePredicate(restored.dueDate, calendar),
      startDate: undefined,
    });
    const search = buildTaskSearchRequest({
      ...restored,
      dueDate: taskDueDatePredicate(restored.dueDate, calendar),
      startDate: undefined,
      userId: 'user',
      query: 'review',
      matchType: 'partial',
    });
    expect(query.documents).toEqual(TASK);
    expect(query.properties).toEqual(
      entityRef('00000001-0000-0000-0000-000000000001', 'user')
    );
    expect(search.body.filters?.property_filters?.[0]?.entity_ids).toEqual([
      'user',
    ]);
    expect(config.filters.tags).toEqual([]);
    expect(issues.map(({ path }) => path.join('.'))).toEqual(
      expect.arrayContaining([
        'filters.statusOptionIds.0',
        'filters.assignees.1.type',
        'filters.tags.0',
        'filters.tags.1',
        'filters.futureFilter',
      ])
    );
  });

  it.each([
    null,
    {
      kind: 'tasks',
      version: 99,
      filters: { assignees: [{ type: 'viewer' }] },
    },
    {
      kind: 'tasks',
      version: 1,
      filters: {
        statusOptionIds: ['invalid'],
        priorityOptionIds: [],
        assignees: [{ type: 'robot' }],
        creators: [],
        tags: [],
      },
    },
  ])(
    'shows unfiltered tasks when no saved filters can be applied: %j',
    (value) => {
      const { config, issues } = readTaskSavedView(value);
      const restored = materializeTaskSavedView(config);
      const query = taskQuery({
        ...options,
        ...restored,
        dueDate: taskDueDatePredicate(restored.dueDate, calendar),
        startDate: undefined,
      });
      expect(query.documents).toEqual(TASK);
      expect(query.properties).toBeUndefined();
      expect(Object.values(restored.facets).flat()).toEqual([]);
      expect(issues.length).toBeGreaterThan(0);
    }
  );

  it('resolves relative people separately for every viewer in lists and searches', () => {
    for (const viewer of ['macro|a@example.com', 'macro|b@example.com']) {
      const facets = { assignees: ['@viewer'], 'created-by': ['@viewer'] };
      const query = taskQuery({ ...options, userId: viewer, facets });
      const search = buildTaskSearchRequest({
        query: 'review',
        matchType: 'partial',
        tab: 'team-tasks',
        userId: viewer,
        facets,
      });
      expect(query.properties).toEqual(
        entityRef('00000001-0000-0000-0000-000000000001', viewer)
      );
      expect(search.body.filters?.document_filters?.owners).toEqual([viewer]);
      expect(search.body.filters?.property_filters?.[0]?.entity_ids).toEqual([
        viewer,
      ]);
    }
  });

  it('keeps stored tag and unknown status clauses when viewer metadata is unavailable', () => {
    const tag = '20000000-0000-4000-8000-000000000001';
    const property = '10000000-0000-4000-8000-000000000001';
    const status = '30000000-0000-4000-8000-000000000001';
    const facets = { tags: [tag], status: [status] };
    const facetContext = {
      tagPropertyDefinitionByOptionId: new Map([[tag, property]]),
    };
    const query = taskQuery({ ...options, facets, facetContext });
    const search = buildTaskSearchRequest({
      query: 'review',
      matchType: 'partial',
      tab: 'team-tasks',
      userId: 'viewer',
      facets,
      facetContext,
    });
    expect(JSON.stringify(query.properties)).toContain(tag);
    expect(JSON.stringify(query.properties)).toContain(property);
    expect(JSON.stringify(query.properties)).toContain(status);
    expect(search.body.filters?.tag_option_ids).toEqual([tag]);
    expect(search.body.filters?.property_filters?.[0]?.option_ids).toEqual([
      status,
    ]);
  });
});

describe('Project task filters', () => {
  const projectIds = [
    '10000000-0000-4000-8000-000000000001',
    '10000000-0000-4000-8000-000000000002',
  ];

  it('keeps project alternatives in saved views, list queries and search', () => {
    const saved = captureTaskSavedView({
      tab: 'team-tasks',
      facets: { project: [projectIds[1], projectIds[0], projectIds[0]] },
      context: { tagPropertyDefinitionByOptionId: new Map() },
    });
    expect(saved.isOk()).toBe(true);
    if (saved.isErr()) throw new Error(saved.error);
    expect(saved.value.filters.projectIds).toEqual(projectIds);

    const restored = materializeTaskSavedView(saved.value);
    expect(restored.facets.project).toEqual(projectIds);
    expect(
      taskQuery({
        ...options,
        ...restored,
        dueDate: undefined,
        startDate: undefined,
      }).properties
    ).toEqual(
      or(...projectIds.map((id) => entityRef(SYSTEM_PROPERTY_IDS.PROJECT, id)))
    );
    expect(
      buildTaskSearchRequest({
        ...restored,
        dueDate: undefined,
        startDate: undefined,
        userId: 'viewer',
        query: 'launch',
        matchType: 'partial',
      }).body.filters?.property_filters
    ).toContainEqual({
      property_definition_id: SYSTEM_PROPERTY_IDS.PROJECT,
      entity_type: 'TASK',
      entity_ids: projectIds,
    });
  });

  it('reads old definitions and retains valid projects beside malformed entries', () => {
    const filters = {
      statusOptionIds: [],
      priorityOptionIds: [],
      assignees: [],
      creators: [],
      tags: [],
    };
    const old = readTaskSavedView({ kind: 'tasks', version: 1, filters });
    expect(old.issues).toEqual([]);
    expect(materializeTaskSavedView(old.config).facets.project).toBeUndefined();

    const partial = readTaskSavedView({
      kind: 'tasks',
      version: 1,
      filters: { ...filters, projectIds: [projectIds[0], 'invalid'] },
    });
    expect(partial.issues.map(({ path }) => path.join('.'))).toContain(
      'filters.projectIds.1'
    );
    expect(materializeTaskSavedView(partial.config).facets.project).toEqual([
      projectIds[0],
    ]);
  });
});

it('searches a date sort by Updated, newest first, whatever direction it carries', () => {
  const query = taskQuery({
    ...options,
    facets: {},
    crm: { type: 'contact', id: 'contact-1' },
    nameContains: 'renewal',
    sort: [{ id: 'due_date_earliest', reversed: true }],
  });
  expect(query.sort).toMatchObject({
    sortMethod: 'UPDATED_AT',
    sortDirection: 'DESC',
  });
});

describe('assignee picker viewer selection', () => {
  it('shows fixed self and semantic self as one selection without rewriting saved filters', () => {
    const ids = [
      'macro|other@example.com',
      'macro|viewer@example.com',
      '@viewer',
    ];
    expect(
      taskAssigneeSelection(ids, 'macro|viewer@example.com', true)
    ).toEqual(['macro|other@example.com', '@viewer']);
    expect(ids).toEqual([
      'macro|other@example.com',
      'macro|viewer@example.com',
      '@viewer',
    ]);
    expect(
      taskAssigneeSelection(ids, 'macro|viewer@example.com', false)
    ).toEqual(ids);
    expect(taskAssigneeSelection(ids, undefined, true)).toEqual(ids);
  });

  it('removes both self aliases when unchecking Me and can reselect it', () => {
    const ids = [
      'macro|viewer@example.com',
      '@viewer',
      'macro|other@example.com',
    ];
    const cleared = setTaskAssigneeSelected(
      ids,
      '@viewer',
      false,
      'macro|viewer@example.com'
    );
    expect(cleared).toEqual(['macro|other@example.com']);
    expect(
      setTaskAssigneeSelected(
        cleared,
        '@viewer',
        true,
        'macro|viewer@example.com'
      )
    ).toEqual(['macro|other@example.com', '@viewer']);
  });

  it('keeps an existing fixed-self filter fixed when selecting its visible Me row', () => {
    expect(
      setTaskAssigneeSelected(
        ['macro|viewer@example.com'],
        '@viewer',
        true,
        'macro|viewer@example.com'
      )
    ).toEqual(['macro|viewer@example.com']);
    expect(
      setTaskAssigneeSelected(
        ['@viewer'],
        '@viewer',
        true,
        'macro|viewer@example.com'
      )
    ).toEqual(['@viewer']);
    expect(
      setTaskAssigneeSelected(
        ['macro|other@example.com'],
        'macro|other@example.com',
        false,
        'macro|viewer@example.com'
      )
    ).toEqual([]);
  });
});

it('lists the viewer once while retaining every other assignee in order', () => {
  const options = [
    { id: 'macro|viewer@example.com', label: 'Viewer (me)' },
    { id: 'macro|teammate@example.com', label: 'Teammate' },
    { id: 'macro|outside@example.com', label: 'Outside person' },
    { id: 'bot|123', label: 'Agent' },
  ];
  const viewer = { id: '@viewer', label: 'Me' };
  expect(
    taskAssigneeOptions(options, viewer, 'macro|viewer@example.com')
  ).toEqual([{ ...viewer, label: 'Me Viewer (me)' }, ...options.slice(1)]);
  expect(
    taskAssigneeOptions(options, undefined, 'macro|viewer@example.com')
  ).toBe(options);
});

it.each([
  { label: 'Example Person (me)', query: 'person' },
  { label: 'Example (moi)', query: 'example' },
  { label: 'viewer@example.com (me)', query: 'viewer@example.com' },
])('keeps the collapsed viewer searchable by $query', ({ label, query }) => {
  const viewer = { id: '@viewer', label: 'Me', content: () => 'Me' };
  const options = taskAssigneeOptions(
    [
      { id: 'macro|viewer@example.com', label },
      { id: 'macro|other@example.com', label: 'Colleague' },
    ],
    viewer,
    'macro|viewer@example.com'
  );
  expect(
    options
      .filter((option) => option.label.toLowerCase().includes(query))
      .map((option) => option.id)
  ).toEqual(['@viewer']);
  expect(options[0].content).toBe(viewer.content);
  expect(
    options
      .filter((option) => option.label.toLowerCase().includes('me'))
      .map((option) => option.id)
  ).toEqual(['@viewer']);
});
