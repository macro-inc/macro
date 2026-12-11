import { openDependentMembers } from '@property/core/task-dependencies';
import {
  PROPERTY_OPTION_IDS,
  SYSTEM_PROPERTY_IDS,
} from '@property/identifiers';
import {
  compareTaskStatuses,
  sourceTaskStatusId,
  systemTaskStatusId,
} from '@property/utils/task-status';
import type { SoupProperty } from '@service-storage/generated/schemas/soupProperty';
import { expect, it } from 'vitest';
import type { TaskEntityWithProperties } from '../types/entity';
import {
  getStatusCategory,
  isTaskClosed,
  isTaskCompleted,
} from './task-properties';

it.each([
  {
    status: PROPERTY_OPTION_IDS.STATUS.COMPLETED,
    stored: false,
    expected: true,
    closed: true,
  },
  {
    status: PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS,
    stored: true,
    expected: false,
    closed: false,
  },
  {
    status: PROPERTY_OPTION_IDS.STATUS.CANCELED,
    stored: true,
    expected: false,
    closed: true,
  },
  {
    status: 'duplicate-status-id',
    stored: true,
    expected: false,
    closed: false,
  },
  { status: null, stored: true, expected: false, closed: false },
  { status: undefined, stored: true, expected: true, closed: true },
  { status: undefined, stored: false, expected: false, closed: false },
])(
  'resolves completion from Status $status before subtype $stored',
  ({ status, stored, expected, closed }) => {
    const properties: SoupProperty[] = [];
    if (status !== undefined) {
      properties.push({
        id: 'status-assignment',
        definition: {
          id: SYSTEM_PROPERTY_IDS.STATUS,
          display_name: 'Status',
          data_type: 'SELECT_STRING',
          is_multi_select: false,
          specific_entity_type: null,
          is_metadata: false,
          is_system: true,
          owner: { scope: 'system' },
          created_at: '2026-01-01T00:00:00Z',
          updated_at: '2026-01-01T00:00:00Z',
        },
        value:
          status === null
            ? undefined
            : { type: 'SelectOption', value: [status] },
      });
    }
    const task: TaskEntityWithProperties = {
      id: 'task',
      name: 'Task',
      ownerId: 'viewer',
      type: 'document',
      fileType: 'md',
      subType: { type: 'task', is_completed: stored },
      properties,
    };
    expect(isTaskCompleted(task)).toBe(expected);
    expect(isTaskClosed(task)).toBe(closed);
  }
);

it('reads catalog option categories from the options the server sent, without guessing', () => {
  const task: TaskEntityWithProperties = {
    id: 'task',
    name: 'Task',
    ownerId: 'viewer',
    type: 'document',
    fileType: 'md',
    subType: { type: 'task', is_completed: true },
    properties: [
      {
        id: 'status-assignment',
        definition: {
          id: SYSTEM_PROPERTY_IDS.STATUS,
          display_name: 'Status',
          data_type: 'SELECT_STRING',
          is_multi_select: false,
          specific_entity_type: null,
          is_metadata: false,
          is_system: true,
          owner: { scope: 'system' },
          created_at: '2026-01-01T00:00:00Z',
          updated_at: '2026-01-01T00:00:00Z',
        },
        value: { type: 'SelectOption', value: ['custom-status-id'] },
      },
    ],
  };

  expect(getStatusCategory(task)).toBeUndefined();
  expect(isTaskClosed(task)).toBe(false);

  task.properties![0].selected_options = [
    { id: 'custom-status-id', group: 'completed', display_order: 3 },
    { id: 'duplicate-status-id', group: 'canceled', display_order: 6 },
  ];
  expect(getStatusCategory(task)).toBe('completed');
  expect(isTaskClosed(task)).toBe(true);

  task.properties![0].value = {
    type: 'SelectOption',
    value: ['duplicate-status-id'],
  };
  expect(getStatusCategory(task)).toBe('canceled');
  expect(isTaskClosed(task)).toBe(true);

  task.properties![0].value = {
    type: 'SelectOption',
    value: [PROPERTY_OPTION_IDS.STATUS.COMPLETED],
  };
  expect(isTaskClosed(task)).toBe(true);

  task.properties![0].value = {
    type: 'SelectOption',
    value: ['unknown-status-id'],
  };
  expect(getStatusCategory(task)).toBeUndefined();
  expect(isTaskClosed(task)).toBe(false);
});
it('counts only proven open dependents and suppresses terminal-task Blocking', () => {
  const members = [
    {
      id: 'open',
      visible: true,
      factsKnown: true,
      status: PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS,
    },
    {
      id: 'complete',
      visible: true,
      factsKnown: true,
      status: PROPERTY_OPTION_IDS.STATUS.COMPLETED,
    },
    {
      id: 'canceled',
      visible: true,
      factsKnown: true,
      status: PROPERTY_OPTION_IDS.STATUS.CANCELED,
    },
    { id: 'loading', visible: true, factsKnown: false },
    { id: 'default-open', visible: true, factsKnown: true },
    { id: 'unknown', visible: true },
    { id: 'hidden', visible: false },
  ];
  expect(
    openDependentMembers(members, PROPERTY_OPTION_IDS.STATUS.NOT_STARTED).map(
      (member) => member.id
    )
  ).toEqual(['open', 'default-open']);
  expect(
    openDependentMembers(members, PROPERTY_OPTION_IDS.STATUS.COMPLETED)
  ).toEqual([]);
  expect(
    openDependentMembers(members, PROPERTY_OPTION_IDS.STATUS.CANCELED)
  ).toEqual([]);
});

it('maps Status options to their source, else to their category', () => {
  const STATUS = PROPERTY_OPTION_IDS.STATUS;
  const review = {
    id: 'team-review',
    group: 'started',
    display_order: 2,
    source_option_id: STATUS.IN_REVIEW,
  };
  const doing = { id: 'team-doing', group: 'started', display_order: 7 };
  const wontfix = { id: 'team-wontfix', group: 'canceled', display_order: 8 };

  expect(sourceTaskStatusId(STATUS.IN_REVIEW)).toBe(STATUS.IN_REVIEW);
  expect(sourceTaskStatusId(review)).toBe(STATUS.IN_REVIEW);
  expect(sourceTaskStatusId(doing)).toBeUndefined();
  expect(sourceTaskStatusId('team-review')).toBeUndefined();

  expect(systemTaskStatusId(review)).toBe(STATUS.IN_REVIEW);
  expect(systemTaskStatusId(doing)).toBe(STATUS.IN_PROGRESS);
  expect(systemTaskStatusId(wontfix)).toBe(STATUS.CANCELED);
  expect(systemTaskStatusId({ id: 'other', group: 'unknown' })).toBeUndefined();
  expect(systemTaskStatusId('unknown')).toBeUndefined();
});

it('orders statuses by category, then catalog order, unknown last', () => {
  const STATUS = PROPERTY_OPTION_IDS.STATUS;
  const sorted = [
    'unknown',
    { id: 'team-done', group: 'completed', display_order: 0 },
    STATUS.IN_REVIEW,
    { id: 'team-doing', group: 'started', display_order: 7 },
    STATUS.BACKLOG,
  ].sort(compareTaskStatuses);
  expect(
    sorted.map((status) => (typeof status === 'string' ? status : status.id))
  ).toEqual([
    STATUS.BACKLOG,
    STATUS.IN_REVIEW,
    'team-doing',
    'team-done',
    'unknown',
  ]);
});
