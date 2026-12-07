import {
  createSoupEntityRow,
  createSoupGroupHeaderRow,
  createSoupLoadMoreRow,
} from '@app/features/soup/collection/rows';
import { PROPERTY_OPTION_IDS } from '@property/constants';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import { propertySortKey } from '@property/utils/sort';
import { toPropertyDefinitionDomain } from '@property/utils/transforms';
import { makeGroupComparator } from '@queries/soup/grouped/api';
import type { GroupMeta } from '@queries/soup/grouped/types';
import { describe, expect, it } from 'vitest';
import { sortTasks } from '../constants';
import { movedTask } from '../core/task-board-optimism';
import {
  createDateBucketBoundaries,
  TASK_DUE_DATE_BUCKETS,
  taskDueDateBucket,
  taskDueDateUrgency,
} from '../core/task-due-date';
import { taskBoardComposerContext } from '../task-composer';
import { boardEntity, boardProperty } from '../tests/task-board-fixture';
import {
  filterTaskBoardColumns,
  taskBoardColumns,
  taskBoardMoveValue,
  taskDeadlineMoveWrites,
  toBoardTask,
} from './task-board';

describe('board query projection', () => {
  it.each([
    [PROPERTY_OPTION_IDS.STATUS.BACKLOG, 'Backlog'],
    [PROPERTY_OPTION_IDS.STATUS.DUPLICATE, 'Duplicate'],
  ])(
    'shows %s as an empty lane and retains assigned tasks',
    (statusId, label) => {
      expect(
        taskBoardColumns([], 'status', true).find(({ id }) => id === statusId)
      ).toMatchObject({ label, tasks: [] });
      const rows = [
        createSoupEntityRow(
          boardEntity('retained', [
            boardProperty(SYSTEM_PROPERTY_IDS.STATUS, {
              type: 'SelectOption',
              value: [statusId],
            }),
          ])
        ),
      ];
      expect(
        taskBoardColumns(rows, 'status', true).find(({ id }) => id === statusId)
      ).toMatchObject({ label, tasks: [{ id: 'retained' }] });
    }
  );

  it('restricts server groups and pagination to selected statuses', () => {
    const allowed = PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS;
    const excluded = PROPERTY_OPTION_IDS.STATUS.COMPLETED;
    const rows = [
      createSoupGroupHeaderRow({ id: excluded, label: 'Completed', count: 10 }),
      createSoupEntityRow(boardEntity('hidden'), { groupId: excluded }),
      createSoupLoadMoreRow({ scopeId: excluded, groupId: excluded }),
      createSoupGroupHeaderRow({
        id: allowed,
        label: 'In progress',
        count: 23,
      }),
      createSoupEntityRow(boardEntity('visible'), { groupId: allowed }),
      createSoupEntityRow(boardEntity('second'), { groupId: allowed }),
      createSoupLoadMoreRow({
        scopeId: allowed,
        groupId: allowed,
        isLoading: true,
      }),
    ];

    const columns = filterTaskBoardColumns(
      taskBoardColumns(rows, 'status', false),
      'status',
      { status: ['in-progress'] }
    );

    expect(columns.map((column) => column.id)).toEqual([allowed]);
    expect(columns[0]).toMatchObject({
      count: 23,
      hasMore: true,
      loadingMore: true,
      tasks: [{ id: 'visible' }, { id: 'second' }],
    });
  });

  it('keeps unresolved status assignments separate from No status', () => {
    const unknownStatus = '00000000-0000-0000-0000-000000000099';
    const columns = taskBoardColumns(
      [
        createSoupEntityRow(
          boardEntity('unresolved', [
            boardProperty(SYSTEM_PROPERTY_IDS.STATUS, {
              type: 'SelectOption',
              value: [unknownStatus],
            }),
          ])
        ),
        createSoupEntityRow(boardEntity('unset')),
      ],
      'status',
      true
    );

    expect(columns.find((column) => column.id === unknownStatus)).toMatchObject(
      {
        tasks: [{ id: 'unresolved', statusId: unknownStatus }],
      }
    );
    expect(columns.find((column) => column.id === '')).toMatchObject({
      tasks: [{ id: 'unset' }],
    });
  });

  it('keeps an unresolved exact status filter from widening the board', () => {
    const id = 'retained-status';
    const columns = taskBoardColumns(
      [
        createSoupGroupHeaderRow({ id, label: 'Retained', count: 1 }),
        createSoupEntityRow(boardEntity('retained'), { groupId: id }),
        createSoupEntityRow(boardEntity('unfiltered')),
      ],
      'status',
      false
    );
    expect(
      filterTaskBoardColumns(columns, 'status', { status: [id] }).map(
        (column) => column.id
      )
    ).toEqual([id]);
    expect(
      filterTaskBoardColumns(columns, 'status', {
        status: ['unavailable-selection'],
      })
    ).toEqual([]);
  });

  it('places the undated column first even when grouped rows arrive later', () => {
    const columns = taskBoardColumns(
      [
        createSoupGroupHeaderRow({ id: 'overdue', label: 'Overdue', count: 1 }),
        createSoupEntityRow(boardEntity('task'), { groupId: 'overdue' }),
      ],
      'due_date',
      false
    );
    expect(columns.map((column) => column.id)).toEqual([
      'no_due_date',
      'overdue',
      'today',
      'tomorrow',
      'next_7_days',
      'later',
    ]);
  });

  it('uses local calendar boundaries and ignores urgency for closed tasks', () => {
    const calendar = createDateBucketBoundaries(
      new Date('2025-03-09T12:00:00Z'),
      'America/New_York'
    );
    expect(taskDueDateUrgency('2025-03-09T04:59:59Z', false, calendar)).toBe(
      'danger'
    );
    expect(taskDueDateUrgency('2025-03-09T05:00:00Z', false, calendar)).toBe(
      'warning'
    );
    expect(taskDueDateUrgency('2025-03-10T04:00:00Z', false, calendar)).toBe(
      'warning'
    );
    expect(taskDueDateUrgency('2025-03-11T03:59:59Z', false, calendar)).toBe(
      'warning'
    );
    expect(
      taskDueDateUrgency('2025-03-11T04:00:00Z', false, calendar)
    ).toBeUndefined();
    expect(
      taskDueDateUrgency('2025-03-17T03:59:59Z', false, calendar)
    ).toBeUndefined();
    expect(
      taskDueDateUrgency('2025-03-09T04:59:59Z', true, calendar)
    ).toBeUndefined();
    expect(taskDueDateUrgency(undefined, false, calendar)).toBeUndefined();
  });

  it('marks a due date with a time overdue once that moment passes', () => {
    const calendar = createDateBucketBoundaries(
      new Date('2025-03-09T18:00:00Z'),
      'America/New_York'
    );
    const timed = { now: Date.parse('2025-03-09T18:00:00Z') };
    expect(
      taskDueDateUrgency('2025-03-09T17:00:00Z', false, calendar, timed)
    ).toBe('danger');
    expect(
      taskDueDateUrgency('2025-03-09T19:00:00Z', false, calendar, timed)
    ).toBe('warning');
    expect(taskDueDateUrgency('2025-03-09T17:00:00Z', false, calendar)).toBe(
      'warning'
    );
  });

  it('keeps completed and canceled board tasks neutral', () => {
    for (const status of [
      PROPERTY_OPTION_IDS.STATUS.COMPLETED,
      PROPERTY_OPTION_IDS.STATUS.CANCELED,
    ]) {
      const task = boardEntity('closed', [
        boardProperty(
          SYSTEM_PROPERTY_IDS.STATUS,
          { type: 'SelectOption', value: [status] },
          'SELECT_STRING'
        ),
        boardProperty(
          SYSTEM_PROPERTY_IDS.DUE_DATE,
          { type: 'Date', value: '2025-03-08T12:00:00Z' },
          'DATE'
        ),
      ]);
      const projected = toBoardTask(task);
      expect(projected.closed).toBe(true);
    }
  });

  it('keeps the subtype hint separate when reopening a completed Status', () => {
    const task = boardEntity('reopen', [
      boardProperty(
        SYSTEM_PROPERTY_IDS.STATUS,
        { type: 'SelectOption', value: [PROPERTY_OPTION_IDS.STATUS.COMPLETED] },
        'SELECT_STRING'
      ),
    ]);
    const projected = toBoardTask(task);
    expect(projected).toMatchObject({
      subtypeCompleted: false,
      completed: true,
      closed: true,
    });
    const reopened = movedTask(projected, 'status', {
      id: task.id,
      fromLane: PROPERTY_OPTION_IDS.STATUS.COMPLETED,
      toLane: PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS,
    });
    expect(reopened).toMatchObject({
      subtypeCompleted: false,
      completed: false,
      closed: false,
    });
  });

  it('deduplicates multi-assignee search placements and preserves hit order when filtering', () => {
    const first = boardEntity('first', [
      boardProperty(SYSTEM_PROPERTY_IDS.ASSIGNEES, {
        type: 'EntityReference',
        value: [
          { entity_id: 'alice', entity_type: 'USER' },
          { entity_id: 'bob', entity_type: 'USER' },
        ],
      }),
    ]);
    const rows = [
      createSoupEntityRow(first),
      createSoupEntityRow(first),
      createSoupEntityRow(
        boardEntity('second', [
          boardProperty(SYSTEM_PROPERTY_IDS.ASSIGNEES, {
            type: 'EntityReference',
            value: [{ entity_id: 'bob', entity_type: 'USER' }],
          }),
        ])
      ),
    ];
    const columns = taskBoardColumns(rows, 'assignee', true);

    expect(
      columns.find((column) => column.id === 'alice')?.tasks
    ).toMatchObject([{ id: 'first' }]);
    expect(columns.find((column) => column.id === 'bob')).toMatchObject({
      count: undefined,
      tasks: [{ id: 'first' }, { id: 'second' }],
    });
    expect(
      filterTaskBoardColumns(columns, 'assignee', {
        assignees: ['bob'],
      }).map((column) => column.id)
    ).toEqual(['bob']);
  });
});

describe('board property writes', () => {
  const entity = boardEntity('task', [
    boardProperty(SYSTEM_PROPERTY_IDS.ASSIGNEES, {
      type: 'EntityReference',
      value: [
        { entity_id: 'alice', entity_type: 'USER' },
        { entity_id: 'agent', entity_type: 'USER' },
      ],
    }),
  ]);

  it('preserves other assignees when replacing one', () => {
    expect(
      taskBoardMoveValue(entity, 'assignee', {
        id: 'task',
        fromLane: 'alice',
        toLane: 'bob',
      })
    ).toEqual({
      valueType: 'ENTITY',
      refs: [
        { entity_id: 'agent', entity_type: 'USER' },
        { entity_id: 'bob', entity_type: 'USER' },
      ],
    });
  });
});

describe('board task drafts', () => {
  it('keeps host presets and seeds dates within the chosen bucket across DST', () => {
    const calendar = createDateBucketBoundaries(
      new Date('2025-03-09T12:00:00Z'),
      'America/New_York'
    );
    const project = {
      valueType: 'ENTITY' as const,
      refs: [{ entity_id: 'project', entity_type: 'INITIATIVE' as const }],
    };
    const presets = new Map<string, Date | null | undefined>();
    for (const { id } of TASK_DUE_DATE_BUCKETS) {
      const draft = taskBoardComposerContext({
        grouping: 'due_date',
        columnId: id,
        calendar,
        context: {
          key: 'project-view',
          visiblePropertyIds: [SYSTEM_PROPERTY_IDS.PROJECT],
          initialPropertyValues: {
            [SYSTEM_PROPERTY_IDS.PROJECT]: project,
            [SYSTEM_PROPERTY_IDS.DUE_DATE]: {
              valueType: 'DATE',
              value: new Date('2025-03-01T05:00:00Z'),
            },
          },
        },
      });
      const dueDate =
        draft.initialPropertyValues?.[SYSTEM_PROPERTY_IDS.DUE_DATE];
      expect(dueDate?.valueType).toBe('DATE');
      if (dueDate?.valueType !== 'DATE') throw new Error('Missing date preset');
      expect(taskDueDateBucket(dueDate.value?.toISOString(), calendar)).toBe(
        id
      );
      expect(
        draft.initialPropertyValues?.[SYSTEM_PROPERTY_IDS.PROJECT]
      ).toEqual(project);
      expect(draft.visiblePropertyIds).toContain(SYSTEM_PROPERTY_IDS.DUE_DATE);
      presets.set(id, dueDate.value);
    }
    expect(presets.get('tomorrow')?.toISOString()).toBe(
      '2025-03-10T04:00:00.000Z'
    );
    expect(presets.get('no_due_date')).toBeNull();
  });

  it('scopes dated drafts to their local day and timezone', () => {
    const before = createDateBucketBoundaries(
      new Date('2025-03-09T04:59:59Z'),
      'America/New_York'
    );
    const after = createDateBucketBoundaries(
      new Date('2025-03-09T05:00:00Z'),
      'America/New_York'
    );
    const later = createDateBucketBoundaries(
      new Date('2025-03-09T18:00:00Z'),
      'America/New_York'
    );
    const utc = createDateBucketBoundaries(
      new Date('2025-03-09T18:00:00Z'),
      'UTC'
    );
    for (const { id } of TASK_DUE_DATE_BUCKETS) {
      if (id === 'no_due_date') continue;
      const draft = (calendar: typeof before) =>
        taskBoardComposerContext({
          grouping: 'due_date',
          columnId: id,
          scopeKey: 'project-view',
          calendar,
        });
      expect(draft(after).key).not.toBe(draft(before).key);
      expect(draft(after).key).toBe(draft(later).key);
      expect(draft(utc).key).not.toBe(draft(later).key);
    }
    for (const grouping of ['due_date', 'status', 'assignee'] as const) {
      const draft = (calendar: typeof before) =>
        taskBoardComposerContext({
          grouping,
          columnId: grouping === 'due_date' ? 'no_due_date' : '',
          scopeKey: 'project-view',
          calendar,
        });
      expect(draft(after).key).toBe(draft(before).key);
      expect(draft(utc).key).toBe(draft(later).key);
    }
  });
});

describe('property sorting', () => {
  it('keeps missing and wrong-type dates last and breaks date ties by update then descending id', () => {
    const property = (date: string) =>
      boardProperty(
        SYSTEM_PROPERTY_IDS.DUE_DATE,
        { type: 'Date', value: date },
        'DATE'
      );
    const older = {
      ...boardEntity('a', [property('2026-10-28T00:00:00Z')]),
      updatedAt: '2026-10-01T00:00:00Z',
    };
    const newer = {
      ...boardEntity('b', older.properties),
      updatedAt: '2026-10-02T00:00:00Z',
    };
    const tied = { ...newer, id: 'c' };
    const later = {
      ...boardEntity('later', [property('2026-10-29T00:00:00Z')]),
      updatedAt: '2026-10-03T00:00:00Z',
    };
    const absent = {
      ...boardEntity('missing'),
      updatedAt: '2026-10-02T00:00:00Z',
    };
    const wrongType = {
      ...boardEntity('wrong', [
        boardProperty(
          SYSTEM_PROPERTY_IDS.DUE_DATE,
          { type: 'Number', value: 0 },
          'DATE'
        ),
      ]),
      updatedAt: '2026-10-01T00:00:00Z',
    };
    const rows = [absent, older, wrongType, later, newer, tied];
    expect(
      sortTasks(rows, [{ id: 'due_date_earliest' }]).map((row) => row.id)
    ).toEqual(['c', 'b', 'a', 'later', 'missing', 'wrong']);
    expect(
      sortTasks(rows, [{ id: 'due_date_latest' }]).map((row) => row.id)
    ).toEqual(['later', 'c', 'b', 'a', 'missing', 'wrong']);
    expect(propertySortKey(property('2026-10-28T00:00:00.000001Z'))).toBe(
      1793145600000001
    );
    expect(propertySortKey(property('1969-12-31T23:59:59.999999Z'))).toBe(-1);
    expect(propertySortKey(property('2026-02-30T00:00:00Z'))).toBeUndefined();
  });

  it('orders a whole day by its midnight in the zone the list sent, as Soup does', () => {
    const due = (id: string, value: string, hasTime?: boolean) =>
      boardEntity(id, [
        boardProperty(
          SYSTEM_PROPERTY_IDS.DUE_DATE,
          { type: 'Date', value, ...(hasTime && { has_time: true }) },
          'DATE'
        ),
      ]);
    // Dec 5 as a whole day, and 03:00 UTC on Dec 5, which is the evening of
    // Dec 4 in Los Angeles and the afternoon of Dec 5 in Auckland.
    const rows = [
      due('morning', '2026-12-05T03:00:00Z', true),
      due('day', '2026-12-05T00:00:00Z'),
    ];
    const order = (timeZone?: string) =>
      sortTasks(rows, [{ id: 'due_date_earliest' }], undefined, timeZone).map(
        (row) => row.id
      );

    expect(order()).toEqual(['day', 'morning']);
    expect(order('America/Los_Angeles')).toEqual(['morning', 'day']);
    expect(order('Pacific/Auckland')).toEqual(['day', 'morning']);
  });

  it('uses cached option display order rather than option labels or identifiers', () => {
    const id = SYSTEM_PROPERTY_IDS.PRIORITY;
    const high = boardProperty(
      id,
      { type: 'SelectOption', value: ['custom-first', 'custom-second'] },
      'SELECT_STRING'
    );
    const low = boardProperty(
      id,
      { type: 'SelectOption', value: ['custom-first'] },
      'SELECT_STRING'
    );
    const definition = toPropertyDefinitionDomain(high.definition, [
      {
        id: 'custom-first',
        property_definition_id: id,
        display_order: 0,
        value: { type: 'string', value: 'Urgent' },
        color: null,
        created_at: '',
        updated_at: '',
      },
      {
        id: 'custom-second',
        property_definition_id: id,
        display_order: 3,
        value: { type: 'string', value: 'Low' },
        color: null,
        created_at: '',
        updated_at: '',
      },
    ]);
    // Multi-select uses the lowest option order, not the highest.
    expect(propertySortKey(high, definition.options)).toBe(0);
    expect(
      propertySortKey(
        high,
        definition.options?.map((option) => ({
          ...option,
          property_definition_id: 'another-definition',
        }))
      )
    ).toBeUndefined();
    const second = boardProperty(
      id,
      { type: 'SelectOption', value: ['custom-second'] },
      'SELECT_STRING'
    );
    const rows = [
      boardEntity('a', [low]),
      boardEntity('b', [second]),
      boardEntity('missing'),
    ];
    const definitions = new Map([[id, definition]]);
    expect(
      sortTasks(rows, [{ id: 'priority' }], definitions).map((row) => row.id)
    ).toEqual(['b', 'a', 'missing']);
    expect(
      sortTasks(rows, [{ id: 'priority', reversed: true }], definitions).map(
        (row) => row.id
      )
    ).toEqual(['a', 'b', 'missing']);
  });

  it('orders titles case-insensitively, reverses on demand, and breaks ties by update then descending id', () => {
    const titled = (id: string, name: string, updatedAt: string) => ({
      ...boardEntity(id),
      name,
      updatedAt,
    });
    const rows = [
      titled('zeta', 'zeta plan', '2026-10-01T00:00:00Z'),
      titled('alpha', 'Alpha plan', '2026-10-02T00:00:00Z'),
      titled('older-tie', 'Beta plan', '2026-10-01T00:00:00Z'),
      titled('newer-tie', 'beta plan', '2026-10-03T00:00:00Z'),
    ];

    expect(sortTasks(rows, [{ id: 'title' }]).map((row) => row.id)).toEqual([
      'alpha',
      'newer-tie',
      'older-tie',
      'zeta',
    ]);
    expect(
      sortTasks(rows, [{ id: 'title', reversed: true }]).map((row) => row.id)
    ).toEqual(['zeta', 'newer-tie', 'older-tie', 'alpha']);
  });

  it('uses server option display order for groups and leaves missing values last', () => {
    for (const propertyDefinitionId of [
      SYSTEM_PROPERTY_IDS.STATUS,
      SYSTEM_PROPERTY_IDS.PRIORITY,
    ]) {
      const groups: GroupMeta[] = [
        {
          key: '',
          label: 'Not Set',
          displayOrder: null,
          itemIds: [],
          totalCount: 0,
          nextCursor: null,
        },
        {
          key: 'later',
          label: 'A',
          displayOrder: 3,
          itemIds: [],
          totalCount: 0,
          nextCursor: null,
        },
        {
          key: 'earlier',
          label: 'Z',
          displayOrder: 0,
          itemIds: [],
          totalCount: 0,
          nextCursor: null,
        },
      ];
      expect(
        groups
          .sort(makeGroupComparator({ type: 'property', propertyDefinitionId }))
          .map((group) => group.key)
      ).toEqual(['earlier', 'later', '']);
    }
  });
});

describe('deadline moves', () => {
  const timeZone = 'America/New_York';
  // Nov 24, 2026, midnight in New York: the Today column's day.
  const today = '2026-11-24T05:00:00.000Z';
  const date = (value: string, hasTime = false) => ({
    type: 'Date' as const,
    value,
    ...(hasTime ? { has_time: true } : {}),
  });
  const task = (
    start: ReturnType<typeof date> | undefined,
    due: ReturnType<typeof date>
  ) =>
    boardEntity('task', [
      ...(start
        ? [boardProperty(SYSTEM_PROPERTY_IDS.START_DATE, start, 'DATE')]
        : []),
      boardProperty(SYSTEM_PROPERTY_IDS.DUE_DATE, due, 'DATE'),
    ]);

  it("keeps the due date's time of day on the new day", () => {
    expect(
      taskDeadlineMoveWrites(
        task(
          date('2026-11-24T20:00:00Z', true),
          date('2026-11-28T22:00:00Z', true)
        ),
        today,
        timeZone
      )
    ).toEqual([
      {
        field: 'due',
        apiValues: {
          valueType: 'DATE',
          value: new Date('2026-11-24T22:00:00Z'),
          hasTime: true,
        },
      },
    ]);
  });

  it('moves a start left after the due date to the same moment, saved first', () => {
    const moved = {
      valueType: 'DATE' as const,
      value: new Date('2026-11-24T22:00:00Z'),
      hasTime: true,
    };
    expect(
      taskDeadlineMoveWrites(
        task(
          date('2026-11-25T20:00:00Z', true),
          date('2026-11-28T22:00:00Z', true)
        ),
        today,
        timeZone
      )
    ).toEqual([
      { field: 'start', apiValues: moved },
      { field: 'due', apiValues: moved },
    ]);
  });

  it('keeps a due date without a time a whole day, and clears only the due date', () => {
    expect(
      taskDeadlineMoveWrites(
        task(undefined, date('2026-11-28T05:00:00Z')),
        today,
        timeZone
      )
    ).toEqual([
      {
        field: 'due',
        apiValues: { valueType: 'DATE', value: new Date(today) },
      },
    ]);
    expect(
      taskDeadlineMoveWrites(
        task(
          date('2026-11-25T20:00:00Z', true),
          date('2026-11-28T22:00:00Z', true)
        ),
        null,
        timeZone
      )
    ).toEqual([
      { field: 'due', apiValues: { valueType: 'DATE', value: null } },
    ]);
  });

  it('keeps the time of day across a clock change', () => {
    // 5 PM on Oct 30 (EDT) moved to Nov 2 (EST) is still 5 PM.
    expect(
      taskDeadlineMoveWrites(
        task(undefined, date('2026-10-30T21:00:00Z', true)),
        '2026-11-02T05:00:00.000Z',
        timeZone
      )
    ).toEqual([
      {
        field: 'due',
        apiValues: {
          valueType: 'DATE',
          value: new Date('2026-11-02T22:00:00Z'),
          hasTime: true,
        },
      },
    ]);
  });
});
