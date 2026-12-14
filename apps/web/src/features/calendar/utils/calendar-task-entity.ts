import {
  type DateBucketBoundaries,
  taskDueDateUrgency,
} from '@app/features/tasks-view/core/task-due-date';
import { getTaskStatus, type TaskEntityWithProperties } from '@entity';
import { soupPropertyToProperty } from '@entity/extractors-property';
import {
  getTaskAssigneeIds,
  getTaskDueDate,
  isTaskClosed,
} from '@entity/utils/task-properties';
import { SYSTEM_PROPERTY_IDS } from '@property/identifiers';
import type { Property } from '@property/types';
import { startDueOf } from '@property/utils/start-due';
import {
  isCompletedStatus,
  taskStatusCategory,
} from '@property/utils/task-status';
import type { CalendarTask } from '../core/calendar-task';

/** A task as the calendar shows it, with the entity it opens and completes. */
export type CalendarTaskItem = CalendarTask & {
  entity: TaskEntityWithProperties;
  canceled: boolean;
};

/** A task's own property, as its pill and the Tasks list read it. */
export function taskPropertyOf(
  task: TaskEntityWithProperties,
  definitionId: string
): Property | undefined {
  const property = task.properties?.find(
    (candidate) => candidate.definition.id === definitionId
  );
  if (!property) return undefined;
  try {
    return soupPropertyToProperty(property);
  } catch {
    return undefined;
  }
}

/**
 * A task as the calendar shows it. Its due date is read the way the task's
 * pill and list cell read it (`startDueOf`), so a whole day lands on the same
 * calendar day in all three.
 */
export function calendarTaskOf(
  task: TaskEntityWithProperties
): CalendarTaskItem {
  const dates = startDueOf(
    undefined,
    taskPropertyOf(task, SYSTEM_PROPERTY_IDS.DUE_DATE)
  );
  const status = getTaskStatus(task);
  return {
    id: task.id,
    title: task.name,
    due: dates.due ?? undefined,
    timed: dates.timed === true,
    completed:
      isCompletedStatus(status) ||
      (status === undefined && task.subType?.is_completed === true),
    status,
    entity: task,
    canceled: taskStatusCategory(status) === 'canceled',
  };
}

/**
 * Whether removing a hand-added task takes it off the calendar's Tasks list
 * and due flags. My own dated tasks and tasks I planned time on stay listed
 * whether added or not; a task assigned only to others is listed only because
 * I added it.
 */
export function calendarTaskRemovable(
  task: CalendarTaskItem,
  membership: {
    added: boolean;
    planned: boolean;
    viewerId: string | undefined;
  }
): boolean {
  if (!membership.added || membership.planned) return false;
  if (!task.due) return true;
  const viewerId = membership.viewerId;
  return !viewerId || !getTaskAssigneeIds(task.entity).includes(viewerId);
}

/**
 * How urgent an open task's due date reads, by the rule the Tasks list's due
 * date cell uses: `danger` once overdue, `warning` through tomorrow.
 */
export function calendarTaskUrgency(
  task: CalendarTaskItem,
  calendar: DateBucketBoundaries,
  now: number
): 'danger' | 'warning' | undefined {
  return taskDueDateUrgency(
    getTaskDueDate(task.entity),
    isTaskClosed(task.entity),
    calendar,
    task.timed ? { now } : undefined
  );
}
