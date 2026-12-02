import type { TaskEntityWithProperties } from '@entity/types/entity';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import {
  firstPageRecord,
  recordedFirstPage,
  recordedIds,
} from '@queries/soup/graphql/first-page-golden';
import { expect, it } from 'vitest';
import { taskListSoupInput, taskListTaskInfo } from './task-list-input';

it.each([1, 100, 200])(
  'sends the first page and input key a checklist of %i tasks sent before',
  (n) => {
    expect(firstPageRecord(taskListSoupInput(recordedIds('15', n)))).toEqual(
      recordedFirstPage(`task-list-controls.${n}`)
    );
  }
);

it('matches nothing for a checklist with no tasks', () => {
  expect(taskListSoupInput([]).filters?.documentFilter).toEqual({
    literal: { id: '00000000-0000-0000-0000-000000000000' },
  });
});

it('carries the selected category from the authorized catalog into checklist progress', () => {
  const task: TaskEntityWithProperties = {
    id: 'task',
    name: 'Task',
    ownerId: 'viewer',
    type: 'document',
    fileType: 'md',
    subType: { type: 'task', is_completed: false },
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
        value: { type: 'SelectOption', value: ['custom-finished'] },
      },
    ],
  };
  expect(
    taskListTaskInfo(task, new Map([['custom-finished', 'completed']]))
      .statusCategory
  ).toBe('completed');
  expect(taskListTaskInfo(task, new Map()).statusCategory).toBeUndefined();
});
