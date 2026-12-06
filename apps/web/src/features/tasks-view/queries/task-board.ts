import type { FacetSelection } from '@app/features/soup';
import { TZDate } from '@date-fns/tz';
import type { TaskEntityWithProperties } from '@entity/types/entity';
import {
  getTaskAgentId,
  getTaskDueDate,
  getTaskPriorityOptionId,
  getTaskReferencedEntityIds,
  getTaskStatusOptionId,
  isTaskClosed,
  TASK_PRIORITY_OPTIONS,
  TASK_STATUS_OPTIONS,
} from '@entity/utils/task-properties';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { PropertyApiValues } from '@property/types';
import type { DateField } from '@property/utils/start-due';
import { readStoredDate } from '@property/utils/whole-day';
import {
  moveTaskAssignees,
  type TaskBoardColumn,
  type TaskBoardGrouping,
  type TaskBoardMove,
  type TaskBoardTask,
  taskBoardGroupKeys,
} from '../core/task-board';
import {
  type DateBucketBoundaries,
  isTaskDueDateBucket,
  TASK_DUE_DATE_BUCKETS,
  type TaskDatePredicate,
  taskDueDateBucket,
  taskDueDateBucketMatchesFilter,
} from '../core/task-due-date';
import {
  EMPTY_TASK_FACET_CONTEXT,
  getTaskFacetOption,
} from '../filters/task-facets';
import type { TasksDataSourceItem } from './use-tasks-query';

const BOARD_PROPERTY_IDS = {
  status: SYSTEM_PROPERTY_IDS.STATUS,
  priority: SYSTEM_PROPERTY_IDS.PRIORITY,
  assignee: SYSTEM_PROPERTY_IDS.ASSIGNEES,
  agent: SYSTEM_PROPERTY_IDS.AGENT,
  project: SYSTEM_PROPERTY_IDS.PROJECT,
  due_date: SYSTEM_PROPERTY_IDS.DUE_DATE,
};

export function taskBoardPropertyId(grouping: TaskBoardGrouping): string {
  return BOARD_PROPERTY_IDS[grouping];
}

export function toBoardTask(
  task: TaskEntityWithProperties,
  calendar?: DateBucketBoundaries
): TaskBoardTask {
  return {
    id: task.id,
    name: task.name,
    dueDate: getTaskDueDate(task),
    closed: isTaskClosed(task),
    subtypeCompleted:
      task.subType?.type === 'task' && task.subType.is_completed,
    deadline: calendar
      ? taskDueDateBucket(getTaskDueDate(task), calendar)
      : undefined,
    statusId: getTaskStatusOptionId(task),
    priorityId: getTaskPriorityOptionId(task),
    // Every assignee reference, whatever its type; writes keep the original types.
    assigneeIds: getTaskReferencedEntityIds(
      task,
      SYSTEM_PROPERTY_IDS.ASSIGNEES
    ),
    agentId: getTaskAgentId(task),
    projectIds: getTaskReferencedEntityIds(task, SYSTEM_PROPERTY_IDS.PROJECT),
  };
}

/** Agents are picked in the Assignee filter, so both groupings read its facet. */
export function taskBoardFacetId(grouping: TaskBoardGrouping): string {
  return grouping === 'assignee' || grouping === 'agent'
    ? 'assignees'
    : grouping;
}

function allowedBoardColumns(
  grouping: TaskBoardGrouping,
  facets: FacetSelection
) {
  const facetId = taskBoardFacetId(grouping);
  const selected = facets[facetId] ?? [];
  const columnIds = selected.flatMap((id) => {
    if (grouping === 'agent') {
      // Only picked agents narrow the Agent columns; people filter Assignees.
      const option = getTaskFacetOption(facetId, id, EMPTY_TASK_FACET_CONTEXT);
      return option?.propertyDefinitionId === SYSTEM_PROPERTY_IDS.AGENT
        ? [id]
        : [];
    }

    if (id === '' || grouping === 'project') {
      return [id];
    }

    const option = getTaskFacetOption(facetId, id, EMPTY_TASK_FACET_CONTEXT);

    if (!option) {
      return [];
    }

    if (grouping === 'assignee') {
      if (option.propertyDefinitionId !== SYSTEM_PROPERTY_IDS.ASSIGNEES) {
        return [];
      }
      return [option.propertyEntityId ?? id];
    }

    return option.propertyOptionId ? [option.propertyOptionId] : [];
  });

  return columnIds;
}

export function filterTaskBoardColumns(
  columns: readonly TaskBoardColumn[],
  grouping: TaskBoardGrouping,
  facets: FacetSelection,
  dueDate?: TaskDatePredicate,
  calendar?: DateBucketBoundaries
): TaskBoardColumn[] {
  const allowedColumnIds = allowedBoardColumns(grouping, facets);

  return columns.filter((column) => {
    if (grouping === 'due_date' && calendar && isTaskDueDateBucket(column.id))
      return taskDueDateBucketMatchesFilter(column.id, dueDate, calendar);
    return (
      allowedColumnIds.length === 0 || allowedColumnIds.includes(column.id)
    );
  });
}

/** The query owns pagination and membership; the board never regroups a partial normal page. */
export function taskBoardColumns(
  rows: readonly TasksDataSourceItem[],
  grouping: TaskBoardGrouping,
  searching: boolean,
  calendar?: DateBucketBoundaries
): TaskBoardColumn[] {
  const columns = new Map<
    string,
    Omit<TaskBoardColumn, 'tasks'> & { tasks: TaskBoardTask[] }
  >();

  const addColumn = (id: string, label: string) => {
    let column = columns.get(id);

    if (column) {
      return column;
    }

    column = {
      id,
      label,
      tasks: [],
      count: searching ? undefined : 0,
      hasMore: false,
      loadingMore: false,
    };
    columns.set(id, column);

    return column;
  };

  const options = {
    status: TASK_STATUS_OPTIONS,
    priority: TASK_PRIORITY_OPTIONS,
    assignee: [],
    agent: [],
    project: [],
    due_date: [
      { value: 'no_due_date', label: 'No due date' },
      ...TASK_DUE_DATE_BUCKETS.filter(
        (bucket) => bucket.id !== 'no_due_date'
      ).map((bucket) => ({ value: bucket.id, label: bucket.label })),
    ],
  }[grouping];

  for (const option of options) {
    addColumn(option.value, option.label);
  }

  if (grouping !== 'due_date') {
    addColumn(
      '',
      {
        status: 'No status',
        priority: 'No priority',
        assignee: 'Unassigned',
        agent: 'No agent',
        project: 'No Project',
        due_date: 'No due date',
      }[grouping]
    );
  }

  for (const row of rows) {
    if (row.kind !== 'group-header') {
      continue;
    }

    const column = addColumn(row.groupId, row.label);

    column.count = row.count;
  }

  const seen = new Map<string, Set<string>>();

  for (const row of rows) {
    if (row.kind === 'load-more' && row.groupId !== undefined) {
      const column = columns.get(row.groupId);

      if (column) {
        column.hasMore = true;
        column.loadingMore = !!row.isLoading;
      }
    }

    if (row.kind !== 'entity') {
      continue;
    }

    const task = toBoardTask(row.entity, calendar);
    const keys =
      searching || row.groupId === undefined
        ? taskBoardGroupKeys(task, grouping)
        : [row.groupId];

    for (const key of keys) {
      const column = addColumn(key, key || 'Not set');

      const ids = seen.get(key) ?? new Set<string>();
      seen.set(key, ids);

      if (ids.has(task.id)) {
        continue;
      }

      ids.add(task.id);
      column.tasks.push(task);
    }
  }

  return [...columns.values()].map((column) => ({
    ...column,
    count:
      column.count === undefined
        ? undefined
        : Math.max(column.count, column.tasks.length),
  }));
}

/** One property a drop on a due date column saves. */
export type TaskDeadlineWrite = {
  field: DateField;
  apiValues: PropertyApiValues;
};

function taskDateValue(entity: TaskEntityWithProperties, definitionId: string) {
  const value = entity.properties?.find(
    (property) => property.definition.id === definitionId
  )?.value;
  return value?.type === 'Date' && value.value
    ? {
        at: readStoredDate(value.value, value.has_time).getTime(),
        hasTime: value.has_time === true,
      }
    : undefined;
}

/** The date of `day` at the time of day of `time`, both read in `timeZone`. */
function atTimeOfDay(day: string, time: number, timeZone: string): Date {
  const clock = new TZDate(time, timeZone);
  const at = new TZDate(Date.parse(day), timeZone);
  at.setHours(
    clock.getHours(),
    clock.getMinutes(),
    clock.getSeconds(),
    clock.getMilliseconds()
  );
  return new Date(at.getTime());
}

/**
 * What a drop on a due date column saves, in order. The due date moves to
 * the column's day (`dueDate`, its midnight in the calendar's time zone),
 * keeping its time of day there, or stays a whole day. A start left after
 * it moves to the same moment, as a start time picked past the due date
 * does. That start is saved first: it is earlier than the saved due date,
 * so neither write makes the server pull the start back.
 */
export function taskDeadlineMoveWrites(
  entity: TaskEntityWithProperties,
  dueDate: string | null,
  timeZone: string
): TaskDeadlineWrite[] {
  if (dueDate === null)
    return [{ field: 'due', apiValues: { valueType: 'DATE', value: null } }];
  const due = taskDateValue(entity, SYSTEM_PROPERTY_IDS.DUE_DATE);
  const value = due?.hasTime
    ? atTimeOfDay(dueDate, due.at, timeZone)
    : new Date(dueDate);
  const apiValues: PropertyApiValues = {
    valueType: 'DATE',
    value,
    ...(due?.hasTime ? { hasTime: true } : {}),
  };
  const start = taskDateValue(entity, SYSTEM_PROPERTY_IDS.START_DATE);
  if (start && start.at > value.getTime())
    return [
      { field: 'start', apiValues },
      { field: 'due', apiValues },
    ];
  return [{ field: 'due', apiValues }];
}

/** Preserve untouched assignees and their wire reference types. */
export function taskBoardMoveValue(
  entity: TaskEntityWithProperties,
  grouping: Exclude<TaskBoardGrouping, 'due_date'>,
  move: TaskBoardMove
): PropertyApiValues {
  if (grouping === 'status' || grouping === 'priority') {
    return {
      valueType: 'SELECT_STRING',
      values: move.toLane ? [move.toLane] : null,
    };
  }

  if (grouping === 'project') {
    return {
      valueType: 'ENTITY',
      refs: move.toLane
        ? [{ entity_id: move.toLane, entity_type: 'INITIATIVE' }]
        : null,
    };
  }

  // A task has one agent: the destination replaces it.
  if (grouping === 'agent') {
    return {
      valueType: 'ENTITY',
      refs: move.toLane
        ? [{ entity_id: move.toLane, entity_type: 'USER' }]
        : null,
    };
  }

  const property = entity.properties?.find(
    (property) => property.definition.id === SYSTEM_PROPERTY_IDS.ASSIGNEES
  );
  const refs =
    property?.value?.type === 'EntityReference' &&
    Array.isArray(property.value.value)
      ? property.value.value
      : [];
  const nextIds = moveTaskAssignees(
    toBoardTask(entity).assigneeIds,
    move.fromLane,
    move.toLane
  );

  if (nextIds.length === 0) {
    return { valueType: 'ENTITY', refs: null };
  }

  const nextRefs = nextIds.map((id) => {
    const existing = refs.find((ref) => ref.entity_id === id);

    return existing ?? { entity_id: id, entity_type: 'USER' as const };
  });

  return { valueType: 'ENTITY', refs: nextRefs };
}
