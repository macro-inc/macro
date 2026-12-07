import {
  isTaskEntity,
  type TaskEntityWithProperties,
} from '@entity/types/entity';
import {
  getStatusCategory,
  getTaskAssigneeIds,
  getTaskStatusOptionId,
} from '@entity/utils/task-properties';
import {
  PROPERTY_OPTION_IDS,
  SYSTEM_PROPERTY_IDS,
} from '@property/identifiers';
import type { StatusCategory } from '@service-properties/generated/schemas/statusCategory';
import { taskStatusMatchesQuery } from '../filter-store/task-status-query';
import {
  hasNoPriority,
  isCanceled,
  isCompleted,
  isHighPriority,
  isInProgress,
  isInReview,
  isLowPriority,
  isMediumPriority,
  isNotStarted,
  isOpen,
  isUrgentPriority,
  taskAssignedToUserFilter as taskAssignedToUserPredicate,
  taskFilter as taskPredicate,
} from '../predicates';
import {
  config,
  isTask,
  NO_ASSIGNEE,
  type Predicate,
  propFilter,
} from './base';
import { getMyTasksQuery, isMyTask } from './my-tasks';

const statusFilter = <TId extends string>(
  id: TId,
  category: StatusCategory,
  predicate: typeof isCompleted
) =>
  config({
    id,
    predicate: (entity, ctx) =>
      taskStatusMatchesQuery(
        entity,
        ctx.taskStatusQuery,
        ctx.taskStatusCategories
      ) ?? predicate(entity, ctx.taskStatusCategories),
    query: { taskStatusCategories: { include: [category] } },
  });

const priorityFilter = <TId extends string>(
  id: TId,
  priority: string,
  predicate: Predicate
) =>
  config({
    id,
    predicate,
    query: {
      include: {
        properties: [
          propFilter(SYSTEM_PROPERTY_IDS.PRIORITY, 'select', priority),
        ],
      },
    },
  });

const taskBacklogFilter = statusFilter(
  'task-backlog',
  'backlog',
  (entity, categories) =>
    isTaskEntity(entity) && getStatusCategory(entity, categories) === 'backlog'
);

const taskNotStartedFilter = statusFilter(
  'task-not-started',
  'unstarted',
  isNotStarted
);

const taskInProgressFilter = statusFilter(
  'task-in-progress',
  'started',
  isInProgress
);

const taskInReviewFilter = config({
  id: 'task-in-review',
  predicate: (entity, ctx) =>
    taskStatusMatchesQuery(
      entity,
      ctx.taskStatusQuery,
      ctx.taskStatusCategories
    ) ?? isInReview(entity),
  query: {
    include: {
      properties: [
        propFilter(
          SYSTEM_PROPERTY_IDS.STATUS,
          'select',
          PROPERTY_OPTION_IDS.STATUS.IN_REVIEW
        ),
      ],
    },
  },
});

const taskCompletedFilter = statusFilter(
  'task-completed',
  'completed',
  isCompleted
);

const taskCanceledFilter = statusFilter(
  'task-canceled',
  'canceled',
  isCanceled
);

const taskDuplicateFilter = config({
  id: 'task-duplicate',
  predicate: (entity) =>
    isTaskEntity(entity) &&
    getTaskStatusOptionId(entity) === PROPERTY_OPTION_IDS.STATUS.DUPLICATE,
  query: {
    include: {
      properties: [
        propFilter(
          SYSTEM_PROPERTY_IDS.STATUS,
          'select',
          PROPERTY_OPTION_IDS.STATUS.DUPLICATE
        ),
      ],
    },
  },
});

export const activeTaskFilter = config({
  id: 'active-task',
  predicate: (e, ctx) =>
    taskPredicate(e) &&
    (taskStatusMatchesQuery(e, ctx.taskStatusQuery, ctx.taskStatusCategories) ??
      isOpen(e, ctx.taskStatusCategories)),
  query: {
    include: { subType: ['task'] },
    taskStatusCategories: { exclude: ['completed', 'canceled'] },
  },
});

export const TASK_STATUS_FILTERS = [
  taskBacklogFilter,
  taskNotStartedFilter,
  taskInProgressFilter,
  taskInReviewFilter,
  taskCompletedFilter,
  taskCanceledFilter,
  taskDuplicateFilter,
] as const;

const taskUrgentFilter = priorityFilter(
  'task-urgent',
  PROPERTY_OPTION_IDS.PRIORITY.URGENT,
  isUrgentPriority
);

const taskHighPriorityFilter = priorityFilter(
  'task-high-priority',
  PROPERTY_OPTION_IDS.PRIORITY.HIGH,
  isHighPriority
);

const taskMediumPriorityFilter = priorityFilter(
  'task-medium-priority',
  PROPERTY_OPTION_IDS.PRIORITY.MEDIUM,
  isMediumPriority
);

const taskLowPriorityFilter = priorityFilter(
  'task-low-priority',
  PROPERTY_OPTION_IDS.PRIORITY.LOW,
  isLowPriority
);

const taskNoPriorityFilter = config({
  id: 'task-no-priority',
  predicate: hasNoPriority,
  query: {
    ...isTask,
    exclude: {
      properties: [
        propFilter(
          SYSTEM_PROPERTY_IDS.PRIORITY,
          'select',
          PROPERTY_OPTION_IDS.PRIORITY.URGENT
        ),
        propFilter(
          SYSTEM_PROPERTY_IDS.PRIORITY,
          'select',
          PROPERTY_OPTION_IDS.PRIORITY.HIGH
        ),
        propFilter(
          SYSTEM_PROPERTY_IDS.PRIORITY,
          'select',
          PROPERTY_OPTION_IDS.PRIORITY.MEDIUM
        ),
        propFilter(
          SYSTEM_PROPERTY_IDS.PRIORITY,
          'select',
          PROPERTY_OPTION_IDS.PRIORITY.LOW
        ),
      ],
    },
  },
});

export const TASK_PRIORITY_FILTERS = [
  taskUrgentFilter,
  taskHighPriorityFilter,
  taskMediumPriorityFilter,
  taskLowPriorityFilter,
  taskNoPriorityFilter,
] as const;

export const myTasksFilter = config({
  id: 'my-tasks',
  predicate: (e, ctx) => isMyTask(e, ctx.userId),
  query: (ctx) => getMyTasksQuery(ctx.userId ?? ''),
});

export const assignedToMeFilter = config({
  id: 'assigned-to',
  predicate: (e, ctx) => taskAssignedToUserPredicate(() => ctx.userId)(e),
  query: (ctx) => ({
    include: {
      properties: [
        propFilter(SYSTEM_PROPERTY_IDS.ASSIGNEES, 'entity', ctx.userId ?? ''),
      ],
    },
  }),
});

export const assigneeFilter = config({
  id: 'assignee',
  predicate: (e, ctx) => {
    if (!ctx.assignees?.length || !isTaskEntity(e)) return true;
    const ids = getTaskAssigneeIds(e as unknown as TaskEntityWithProperties);
    return ctx.assignees.some((id: string) =>
      id === NO_ASSIGNEE ? ids.length === 0 : ids.includes(id)
    );
  },
  query: (ctx) => {
    if (!ctx.assignees?.length) return {};
    const userIds = ctx.assignees.filter((id: string) => id !== NO_ASSIGNEE);
    if (userIds.length === 0) return isTask;
    return {
      ...isTask,
      include: {
        properties: userIds.map((id: string) =>
          propFilter(SYSTEM_PROPERTY_IDS.ASSIGNEES, 'entity', id)
        ),
      },
    };
  },
});
