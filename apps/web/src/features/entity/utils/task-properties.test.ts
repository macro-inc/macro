import { openDependentMembers } from '@property/core/task-dependencies';
import {
  PROPERTY_OPTION_IDS,
  SYSTEM_PROPERTY_IDS,
} from '@property/identifiers';
import type { TaskStatusCategory } from '@property/utils/task-status';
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

it('uses supplied categories for custom and duplicate status IDs without guessing unknown ones', () => {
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
  const categories = new Map<string, TaskStatusCategory>([
    ['custom-status-id', 'completed'],
    ['duplicate-status-id', 'canceled'],
    [PROPERTY_OPTION_IDS.STATUS.COMPLETED, 'started'],
  ]);

  expect(getStatusCategory(task)).toBeUndefined();
  expect(isTaskClosed(task)).toBe(false);
  expect(getStatusCategory(task, categories)).toBe('completed');
  expect(isTaskClosed(task, categories)).toBe(true);

  task.properties![0].value = {
    type: 'SelectOption',
    value: ['duplicate-status-id'],
  };
  expect(getStatusCategory(task, categories)).toBe('canceled');
  expect(isTaskClosed(task, categories)).toBe(true);

  task.properties![0].value = {
    type: 'SelectOption',
    value: [PROPERTY_OPTION_IDS.STATUS.COMPLETED],
  };
  expect(isTaskClosed(task, categories)).toBe(false);
  expect(isTaskClosed(task)).toBe(true);

  task.properties![0].value = {
    type: 'SelectOption',
    value: ['unknown-status-id'],
  };
  expect(getStatusCategory(task, categories)).toBeUndefined();
  expect(isTaskClosed(task, categories)).toBe(false);
});
it('counts only proven open dependents and suppresses terminal-task Blocking', () => {
  const members = [
    {
      id: 'open',
      visible: true,
      factsKnown: true,
      statusId: PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS,
    },
    {
      id: 'complete',
      visible: true,
      factsKnown: true,
      statusId: PROPERTY_OPTION_IDS.STATUS.COMPLETED,
    },
    {
      id: 'canceled',
      visible: true,
      factsKnown: true,
      statusId: PROPERTY_OPTION_IDS.STATUS.CANCELED,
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
