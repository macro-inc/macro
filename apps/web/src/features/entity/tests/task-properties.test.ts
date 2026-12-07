import { PROPERTY_OPTION_IDS, SYSTEM_PROPERTY_IDS } from '@property/constants';
import {
  isActiveWorkCategory,
  isClosedCategory,
  isCompletedCategory,
  isUnresolvedCategory,
} from '@property/utils/task-status';
import type { SoupProperty } from '@service-storage/generated/schemas';
import { describe, expect, it } from 'vitest';
import {
  activeTaskFilter,
  TASK_STATUS_FILTERS,
} from '../../next-soup/filters/configs/task';
import type { TaskEntityWithProperties } from '../types/entity';
import {
  getStatusCategory,
  getTaskAssigneeIds,
  getTaskStatusOptionId,
  isCurrentUserAssigned,
  isTaskClosed,
  isTaskCompleted,
} from '../utils/task-properties';

const createSoupProperty = (
  definitionId: string,
  value: unknown
): SoupProperty => {
  return {
    definition: { id: definitionId },
    value,
  } as unknown as SoupProperty;
};

const createTask = (props?: {
  isCompleted?: boolean;
  properties?: SoupProperty[];
}): TaskEntityWithProperties => {
  return {
    id: 'task-1',
    name: 'Task',
    ownerId: 'owner-1',
    type: 'document',
    fileType: 'md',
    subType: {
      type: 'task',
      is_completed: props?.isCompleted,
    },
    properties: props?.properties ?? [],
  };
};

describe('task category predicates', () => {
  it('keeps cancellation distinct from successful completion and active work', () => {
    expect(isClosedCategory('canceled')).toBe(true);
    expect(isCompletedCategory('canceled')).toBe(false);
    expect(isActiveWorkCategory('canceled')).toBe(false);
    expect(isUnresolvedCategory('canceled')).toBe(false);
    expect(isActiveWorkCategory('started')).toBe(true);
    expect(isUnresolvedCategory('backlog')).toBe(true);
    expect(isActiveWorkCategory('backlog')).toBe(false);
    expect(isCompletedCategory(undefined)).toBe(false);
    expect(isClosedCategory(undefined)).toBe(false);
    expect(isUnresolvedCategory(undefined)).toBe(false);
  });
  it('uses the authorized category snapshot without retaining a previous scope', () => {
    const entity = createTask({
      isCompleted: true,
      properties: [
        createSoupProperty(SYSTEM_PROPERTY_IDS.STATUS, {
          type: 'SelectOption',
          value: ['custom-finished'],
        }),
      ],
    });
    const categories = new Map([['custom-finished', 'completed' as const]]);
    expect(isTaskCompleted(entity, categories)).toBe(true);
    expect(isTaskClosed(entity, categories)).toBe(true);
    expect(getStatusCategory(entity, new Map())).toBeUndefined();
    expect(isTaskCompleted(entity, new Map())).toBe(false);
    expect(entity.properties?.[0].value).toEqual({
      type: 'SelectOption',
      value: ['custom-finished'],
    });
  });
});

describe('semantic status query parity', () => {
  it('keeps category predicates and query membership aligned for custom statuses', () => {
    const categories = new Map([
      ['custom-finished', 'completed' as const],
      ['custom-canceled', 'canceled' as const],
    ]);
    const context = { taskStatusCategories: categories };
    const entity = createTask({
      properties: [
        createSoupProperty(SYSTEM_PROPERTY_IDS.STATUS, {
          type: 'SelectOption',
          value: ['custom-finished'],
        }),
      ],
    });
    const completed = TASK_STATUS_FILTERS.find(
      (filter) => filter.id === 'task-completed'
    );
    if (!completed) throw new Error('Missing completion filter');
    expect(completed.predicate(entity, context)).toBe(true);
    const query =
      typeof completed.query === 'function'
        ? completed.query(context)
        : completed.query;
    expect(query.taskStatusCategories).toEqual({ include: ['completed'] });
    expect(query.include?.properties).toBeUndefined();
    expect(activeTaskFilter.predicate(entity, context)).toBe(false);
    const activeQuery =
      typeof activeTaskFilter.query === 'function'
        ? activeTaskFilter.query(context)
        : activeTaskFilter.query;
    expect(activeQuery.taskStatusCategories).toEqual({
      exclude: ['completed', 'canceled'],
    });
  });

  it('keeps restored exact status conditions exact after the catalog gains another completed status', () => {
    const completed = TASK_STATUS_FILTERS.find(
      (filter) => filter.id === 'task-completed'
    );
    if (!completed) throw new Error('Missing completion filter');
    const context = {
      taskStatusCategories: new Map([
        ['custom-finished', 'completed' as const],
      ]),
      taskStatusQuery: {
        include: {
          properties: [
            {
              propertyId: SYSTEM_PROPERTY_IDS.STATUS,
              type: 'select' as const,
              value: PROPERTY_OPTION_IDS.STATUS.COMPLETED,
            },
          ],
        },
      },
    };
    const custom = createTask({
      properties: [
        createSoupProperty(SYSTEM_PROPERTY_IDS.STATUS, {
          type: 'SelectOption',
          value: ['custom-finished'],
        }),
      ],
    });
    expect(completed.predicate(custom, context)).toBe(false);
    const builtin = createTask({
      properties: [
        createSoupProperty(SYSTEM_PROPERTY_IDS.STATUS, {
          type: 'SelectOption',
          value: [PROPERTY_OPTION_IDS.STATUS.COMPLETED],
        }),
      ],
    });
    expect(completed.predicate(builtin, context)).toBe(true);
  });
  it('includes In Review in Started while its named filter remains exact', () => {
    const review = TASK_STATUS_FILTERS.find(
      (filter) => filter.id === 'task-in-review'
    );
    const started = TASK_STATUS_FILTERS.find(
      (filter) => filter.id === 'task-in-progress'
    );
    if (!review || !started) throw new Error('Missing status filters');
    const task = createTask({
      properties: [
        createSoupProperty(SYSTEM_PROPERTY_IDS.STATUS, {
          type: 'SelectOption',
          value: [PROPERTY_OPTION_IDS.STATUS.IN_REVIEW],
        }),
      ],
    });
    expect(getStatusCategory(task)).toBe('started');
    expect(started.predicate(task, {})).toBe(true);
    expect(review.predicate(task, {})).toBe(true);
    const inProgress = createTask({
      properties: [
        createSoupProperty(SYSTEM_PROPERTY_IDS.STATUS, {
          type: 'SelectOption',
          value: [PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS],
        }),
      ],
    });
    expect(review.predicate(inProgress, {})).toBe(false);
    const query =
      typeof review.query === 'function' ? review.query({}) : review.query;
    expect(query.taskStatusCategories).toBeUndefined();
    expect(query.include?.properties).toEqual([
      {
        propertyId: SYSTEM_PROPERTY_IDS.STATUS,
        type: 'select',
        value: PROPERTY_OPTION_IDS.STATUS.IN_REVIEW,
      },
    ]);
  });
});

describe('task property helpers', () => {
  describe('getTaskAssigneeIds', () => {
    it('returns only USER entity ids from assignees property', () => {
      const entity = createTask({
        properties: [
          createSoupProperty(SYSTEM_PROPERTY_IDS.ASSIGNEES, {
            type: 'EntityReference',
            value: [
              { entity_type: 'USER', entity_id: 'user-1' },
              { entity_type: 'CHANNEL', entity_id: 'channel-1' },
              { entity_type: 'USER', entity_id: 'user-2' },
            ],
          }),
        ],
      });

      expect(getTaskAssigneeIds(entity)).toEqual(['user-1', 'user-2']);
    });

    it('returns empty array when assignees property is missing', () => {
      const entity = createTask();
      expect(getTaskAssigneeIds(entity)).toEqual([]);
    });
  });

  describe('getTaskStatusOptionId', () => {
    it('returns the single selected status option id', () => {
      const entity = createTask({
        properties: [
          createSoupProperty(SYSTEM_PROPERTY_IDS.STATUS, {
            type: 'SelectOption',
            value: [PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS],
          }),
        ],
      });

      expect(getTaskStatusOptionId(entity)).toBe(
        PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS
      );
    });

    it('returns undefined when status property is missing', () => {
      const entity = createTask();
      expect(getTaskStatusOptionId(entity)).toBeUndefined();
    });

    it('does not render the first status from an invalid multiple selection', () => {
      const entity = createTask({
        isCompleted: true,
        properties: [
          createSoupProperty(SYSTEM_PROPERTY_IDS.STATUS, {
            type: 'SelectOption',
            value: [
              PROPERTY_OPTION_IDS.STATUS.COMPLETED,
              PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS,
            ],
          }),
        ],
      });

      expect(getTaskStatusOptionId(entity)).toBeUndefined();
      expect(getStatusCategory(entity)).toBeUndefined();
      expect(isTaskCompleted(entity)).toBe(false);
    });
  });

  describe('isTaskClosed', () => {
    it('returns true when subtype is marked completed', () => {
      const entity = createTask({ isCompleted: true });
      expect(isTaskClosed(entity)).toBe(true);
    });

    it('returns true for completed status option', () => {
      const entity = createTask({
        properties: [
          createSoupProperty(SYSTEM_PROPERTY_IDS.STATUS, {
            type: 'SelectOption',
            value: [PROPERTY_OPTION_IDS.STATUS.COMPLETED],
          }),
        ],
      });

      expect(isTaskClosed(entity)).toBe(true);
    });

    it('returns false for in-progress status option', () => {
      const entity = createTask({
        properties: [
          createSoupProperty(SYSTEM_PROPERTY_IDS.STATUS, {
            type: 'SelectOption',
            value: [PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS],
          }),
        ],
      });

      expect(isTaskClosed(entity)).toBe(false);
    });
  });

  it('does not treat an unresolved explicit status as completed', () => {
    const entity = createTask({
      isCompleted: true,
      properties: [
        createSoupProperty(SYSTEM_PROPERTY_IDS.STATUS, {
          type: 'SelectOption',
          value: ['00000000-0000-0000-0000-000000000099'],
        }),
      ],
    });

    expect(isTaskClosed(entity)).toBe(false);
  });

  it('does not replace empty or invalid status selections with a completed state', () => {
    const entity = createTask({
      isCompleted: true,
      properties: [
        createSoupProperty(SYSTEM_PROPERTY_IDS.STATUS, {
          type: 'SelectOption',
          value: [],
        }),
      ],
    });
    expect(isTaskClosed(entity)).toBe(false);
    const invalid = createTask({
      isCompleted: true,
      properties: [
        createSoupProperty(SYSTEM_PROPERTY_IDS.STATUS, {
          type: 'SelectOption',
          value: [
            PROPERTY_OPTION_IDS.STATUS.COMPLETED,
            PROPERTY_OPTION_IDS.STATUS.IN_PROGRESS,
          ],
        }),
      ],
    });
    expect(isTaskClosed(invalid)).toBe(false);
  });

  describe('isCurrentUserAssigned', () => {
    it('returns false when current user is undefined', () => {
      const entity = createTask();
      expect(isCurrentUserAssigned(entity, undefined)).toBe(false);
    });

    it('returns true when task has no assignees', () => {
      const entity = createTask();
      expect(isCurrentUserAssigned(entity, 'user-1')).toBe(true);
    });

    it('returns true when current user is assigned', () => {
      const entity = createTask({
        properties: [
          createSoupProperty(SYSTEM_PROPERTY_IDS.ASSIGNEES, {
            type: 'EntityReference',
            value: [{ entity_type: 'USER', entity_id: 'user-1' }],
          }),
        ],
      });

      expect(isCurrentUserAssigned(entity, 'user-1')).toBe(true);
    });

    it('returns false when current user is not assigned', () => {
      const entity = createTask({
        properties: [
          createSoupProperty(SYSTEM_PROPERTY_IDS.ASSIGNEES, {
            type: 'EntityReference',
            value: [{ entity_type: 'USER', entity_id: 'user-2' }],
          }),
        ],
      });

      expect(isCurrentUserAssigned(entity, 'user-1')).toBe(false);
    });
  });
});
